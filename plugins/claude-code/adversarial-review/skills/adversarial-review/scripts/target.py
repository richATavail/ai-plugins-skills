#!/usr/bin/env python3
"""Turn picked paths into the files a review of existing code covers.

Usage:
	target.py measure SELECTION
	target.py divide SELECTION --part ID=PATH [--part ID=PATH]...
		[--scope SCOPE --write RUN_DIR]
	target.py --self-test

SELECTION is:
	--cwd DIR --path PATH [--path PATH]... [--exclude PATH]...
	[--leave-out PATH=REASON]... [--keep PATH]...

`--path` and `--exclude` are what the person picked and excluded, relative to
`--cwd`, their session's directory. `--leave-out` and `--keep` are the
primary agent's decisions on the folders that `measure` flags as likely
dependencies or build output; they are relative to the root it reports. The
mark nearest to a file decides whether it is reviewed.

`measure` prints JSON: the root, the files with their line counts, totals by
folder, the folders still to be decided, what was left out and why, and what
was skipped because git ignores it. A long list is cut, with `files_listed`,
`left_out_listed` or `git_ignored_listed` saying how many of the total are
shown. `divide` checks that every file falls in exactly one
part, `P1`, `P2` and so on; its paths are relative to the root. It prints a
`scope` that identifies the set of files. Given that back with `--write`, and
only if the files are still the same, it writes into the run directory
`parts/<id>.txt` and `scope.txt`, one path per line, and `left_out.jsonl` and
`git_ignored.jsonl`.

Works with or without a git repository, and without git installed. Needs
Python 3.12 or newer and the standard library only.
"""

import argparse
import contextlib
import fnmatch
import hashlib
import io
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
import tomllib
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Final, cast

SHIPPED_CONFIG: Final = Path(__file__).resolve().parent.parent / "config.toml"
"""The defaults the plugin ships, the lowest configuration layer."""

OUTPUT_DIR: Final = ".adversarial-review"
"""Where runs live; never part of what is reviewed."""

SKIPPED_FOLDERS: Final = frozenset({".git", OUTPUT_DIR})
"""Folders passed over without a mention: no one would review them."""

MANIFESTS: Final = (
	"package.json",
	"Cargo.toml",
	"pom.xml",
	"build.gradle",
	"build.gradle.kts",
	"pyproject.toml",
	"go.mod",
	"Podfile",
)
"""Files that make a build folder beside them likely to be generated."""

BINARY_PROBE: Final = 8000
"""Bytes searched for a NUL to call a file binary, as git does."""

LIST_LIMIT: Final = 400
"""Entries of a list `measure` prints; a longer one would flood its reader."""

PART_ID: Final = re.compile(r"P[1-9][0-9]*")
"""What a part of a divided target may be called."""


class TargetError(ValueError):
	"""A selection or division that cannot be used, worded for the person."""


@dataclass(frozen=True, slots=True)
class Selection:
	"""What to review, as given on the command line.

	Attributes:
		cwd: The session's directory; `paths` and `excludes` start from it.
		paths: Files and folders the person picked.
		excludes: Files and folders the person excluded.
		keeps: Flagged folders the agent decided to review, relative to the
			root.
		leave_outs: `PATH=REASON` for folders the agent decided to leave
			out, relative to the root.
	"""

	cwd: Path
	paths: tuple[str, ...]
	excludes: tuple[str, ...] = ()
	keeps: tuple[str, ...] = ()
	leave_outs: tuple[str, ...] = ()


@dataclass(frozen=True, slots=True)
class SourceFile:
	"""A file to review.

	Attributes:
		path: Relative to the root, with `/` separators.
		lines: Its line count.
	"""

	path: str
	lines: int


@dataclass(frozen=True, slots=True)
class Note:
	"""A path with the reason it was flagged or left out.

	Attributes:
		path: Relative to the root.
		reason: Why, in a few words.
	"""

	path: str
	reason: str


@dataclass(frozen=True, slots=True)
class Exclusion:
	"""A path kept out of the review by a decision.

	Attributes:
		path: Relative to the root, or the pattern from the configuration.
		by: `person`, `agent` or `config`.
		reason: Why.
	"""

	path: str
	by: str
	reason: str


@dataclass(frozen=True, slots=True)
class Measurement:
	"""What a selection covers.

	Attributes:
		root: The folder reviewers may read and paths are relative to.
		is_git: Whether the root is a git repository.
		head: The commit checked out; empty without one.
		run_suffix: What a run id ends in: the short commit, `nocommit` or
			`nogit`.
		paths: The person's picks, relative to the root; `.` is the root.
		excluded: What was decided against, and by whom.
		files: The files to review, by path.
		flagged: Likely dependency or build folders awaiting a decision.
			Their files are not in `files`.
		left_out: Paths that cannot be reviewed.
		git_ignored: What git ignores in the picked folders, which is skipped
			unless picked itself. A whole folder is one entry and ends in
			`/`. Kept apart from `left_out`, whose few entries a long list
			would bury.
	"""

	root: Path
	is_git: bool
	head: str
	run_suffix: str
	paths: tuple[str, ...]
	excluded: tuple[Exclusion, ...]
	files: tuple[SourceFile, ...]
	flagged: tuple[Note, ...]
	left_out: tuple[Note, ...]
	git_ignored: tuple[Note, ...]


@dataclass(frozen=True, slots=True)
class _Settings:
	"""The configuration a selection reads.

	Attributes:
		ignored: `[ignore].paths`, without trailing slashes.
		build_folders: `[path].build_folders`.
	"""

	ignored: tuple[str, ...]
	build_folders: frozenset[str]


def _strings(
	config: Mapping[str, object], section: str, key: str, source: Path
) -> tuple[str, ...] | None:
	"""Read a list of strings from a configuration table, if it is there.

	Raises:
		TargetError: If it is there and is not a list of strings.
	"""
	table = config.get(section, {})
	if not isinstance(table, dict):
		raise TargetError(f"{source}: {section} must be a table")
	value = cast("dict[str, object]", table).get(key)
	if value is None:
		return None
	items = cast("list[object]", value) if isinstance(value, list) else [None]
	if not all(isinstance(item, str) for item in items):
		raise TargetError(f"{source}: {section}.{key} must list strings")
	return tuple(cast("list[str]", items))


def _settings(root: Path, home: Path) -> _Settings:
	"""Read the configuration layers, later ones replacing whole keys.

	Raises:
		TargetError: If a file is not valid, or an ignored path uses git's
			`:(...)` forms, which have no meaning without git.
	"""
	ignored: tuple[str, ...] = ()
	folders: tuple[str, ...] = ()
	name = ".claude/adversarial-review"
	for source in (
		SHIPPED_CONFIG,
		home / f"{name}.toml",
		root / f"{name}.toml",
		root / f"{name}.local.toml",
	):
		if not source.is_file():
			continue
		try:
			config = tomllib.loads(source.read_text(encoding="utf-8"))
		except (OSError, ValueError) as error:
			raise TargetError(f"{source}: {error}") from error
		found = _strings(config, "ignore", "paths", source)
		ignored = ignored if found is None else found
		found = _strings(config, "path", "build_folders", source)
		folders = folders if found is None else found
	for pattern in ignored:
		if pattern.startswith(":"):
			raise TargetError(
				f"[ignore].paths: {pattern!r} is not supported when reviewing "
				"existing code; use a plain path or a pattern with *"
			)
	plain = tuple(p.removeprefix("./").rstrip("/") for p in ignored)
	return _Settings(tuple(p for p in plain if p), frozenset(folders))


def _git(folder: Path, *args: str) -> subprocess.CompletedProcess[bytes] | None:
	"""Run git in `folder`, taking paths literally; `None` without git."""
	extra = {"LC_ALL": "C", "GIT_LITERAL_PATHSPECS": "1"}
	try:
		return subprocess.run(
			["git", "-C", str(folder), *args],
			capture_output=True,
			check=False,
			env=os.environ | extra,
		)
	except FileNotFoundError:
		return None


def _git_output(folder: Path, *args: str) -> bytes:
	"""Run a git command that must succeed, and return what it printed.

	Raises:
		TargetError: If it fails.
	"""
	result = _git(folder, *args)
	if result is None or result.returncode != 0:
		detail = b"git is missing" if result is None else result.stderr
		raise TargetError(f"git {args[0]}: {os.fsdecode(detail).strip()}")
	return result.stdout


def _repository(folder: Path) -> Path | None:
	"""The root of the repository `folder` is in, or `None`.

	Raises:
		TargetError: If git refuses the repository. Reading it as a plain
			folder instead would bring in every file it ignores.
	"""
	result = _git(folder, "rev-parse", "--show-toplevel")
	if result is None or b"not a git repository" in result.stderr:
		return None
	if result.returncode != 0:
		raise TargetError(f"git: {os.fsdecode(result.stderr).strip()}")
	return _as_stored(Path(os.fsdecode(result.stdout.removesuffix(b"\n"))))


def _as_stored(path: Path) -> Path:
	"""Spell an absolute path as the disk does.

	Where names are matched without regard to case, `SRC` opens `src`; left
	as typed, it would match neither git's paths nor the person's other marks.
	"""
	stored = Path(path.anchor)
	for name in path.parts[1:]:
		actual = name
		try:
			names = os.listdir(stored)
		except OSError:
			names = [name]
		if name not in names:
			for other in names:
				if other.casefold() == name.casefold():
					actual = other
		stored /= actual
	return stored


def _locate(start: Path, given: str) -> Path:
	"""Resolve a path as given to the file or folder it names.

	A link to a folder becomes that folder. A link to a file keeps its name,
	so that excluding the link does not exclude what it leads to.

	Raises:
		TargetError: If there is nothing there.
	"""
	path = start / given
	if given.startswith("~/") and not os.path.lexists(path):
		path = Path(given).expanduser()
	if not given or not os.path.lexists(path):
		raise TargetError(f"no such file or folder: {given}")
	if path.is_dir():
		return _as_stored(path.resolve())
	return _as_stored(path.parent.resolve() / path.name)


def _relative(path: Path, root: Path) -> str:
	"""The path from `root`, with `/` separators; empty for the root itself."""
	relative = Path(os.path.relpath(path, root)).as_posix()
	return "" if relative == "." else relative


def _shown(relative: str) -> str:
	"""A root-relative path as people write it: the root is a dot."""
	return relative or "."


def _ancestry(path: str) -> Iterator[str]:
	"""A root-relative path, then each folder above it up to the root."""
	while path:
		yield path
		path = path.rpartition("/")[0]
	yield ""


def _nearest[T](marks: Mapping[str, T], path: str) -> str | None:
	"""The closest marked path at or above `path`, or `None`."""
	return next((step for step in _ancestry(path) if step in marks), None)


def _is_within(path: str, folder: str) -> bool:
	"""Whether `path` is `folder` or beneath it."""
	return not folder or path == folder or path.startswith(f"{folder}/")


def _matches(pattern: str, path: str) -> bool:
	"""Whether an ignored path covers a file, as a git pathspec would."""
	if any(char in pattern for char in "*?["):
		return fnmatch.fnmatchcase(path, pattern)
	return _is_within(path, pattern)


@dataclass(frozen=True, slots=True)
class _Marks:
	"""Every decision about paths, and what follows from them.

	Attributes:
		included: By root-relative path, whether that path is reviewed.
		excluded: The decisions against, for the record.
		build_folders: Names of folders to flag.
	"""

	included: Mapping[str, bool]
	excluded: tuple[Exclusion, ...]
	build_folders: frozenset[str]

	def covers(self, path: str) -> bool:
		"""Whether the nearest decision puts `path` in the review."""
		nearest = _nearest(self.included, path)
		return nearest is not None and self.included[nearest]

	def flagged_folder(self, path: str) -> str | None:
		"""The outermost undecided build folder above a covered file.

		Only folders inside the nearest decision count: deciding on a folder,
		or picking a file within it, settles the folders above.
		"""
		nearest = _nearest(self.included, path)
		found: str | None = None
		for step in _ancestry(path.rpartition("/")[0]):
			if step == nearest or not _is_within(step, nearest or ""):
				break
			if step.rpartition("/")[2] in self.build_folders:
				found = step
		return found

	def hidden_folder(self, path: str) -> str | None:
		"""The outermost hidden folder between a covered path and its mark.

		A decision inside a hidden folder makes a walk open it, but reaches
		only what it names; the rest of the folder stays out.
		"""
		nearest = _nearest(self.included, path)
		found: str | None = None
		for step in _ancestry(path):
			if step == nearest or not step:
				break
			if step.rpartition("/")[2].startswith("."):
				found = step
		return found

	def has_beneath(self, folder: str) -> bool:
		"""Whether some decision lies strictly inside `folder`."""
		return any(
			path != folder and _is_within(path, folder)
			for path in self.included
		)


def _person_marks(
	root: Path, picks: list[Path], excludes: list[Path]
) -> dict[str, bool]:
	"""The person's picks and exclusions by root-relative path.

	Raises:
		TargetError: If one path is both.
	"""
	marks = {_relative(path, root): True for path in picks}
	for path in excludes:
		relative = _relative(path, root)
		if marks.get(relative):
			raise TargetError(f"both picked and excluded: {_shown(relative)}")
		marks[relative] = False
	return marks


def _marks(
	root: Path,
	person: dict[str, bool],
	selection: Selection,
	build_folders: frozenset[str],
) -> _Marks:
	"""Add the agent's decisions to the person's.

	Raises:
		TargetError: If the agent decides on a path the person decided on,
			decides twice, or decides outside what was picked.
	"""
	marks = dict(person)
	excluded = [
		Exclusion(_shown(path), "person", "excluded by the person")
		for path, is_in in person.items()
		if not is_in
	]
	decisions = [(kept, None) for kept in selection.keeps]
	decisions += [_split_reason(root, given) for given in selection.leave_outs]
	for given, reason in decisions:
		relative = _relative(_locate(root, given), root)
		if relative in marks:
			raise TargetError(f"decided twice: {_shown(relative)}")
		nearest = _nearest(person, relative)
		if nearest is None or not person[nearest]:
			raise TargetError(f"not in what was picked: {_shown(relative)}")
		marks[relative] = reason is None
		if reason is not None:
			excluded.append(Exclusion(relative, "agent", reason))
	return _Marks(marks, tuple(excluded), build_folders)


def _split_reason(root: Path, given: str) -> tuple[str, str | None]:
	"""Split `PATH=REASON` where the path ends; either may hold an `=`.

	Raises:
		TargetError: If the path does not exist or no reason follows it.
	"""
	splits = [i for i, char in enumerate(given) if char == "="]
	if splits and not any(os.path.lexists(root / given[:i]) for i in splits):
		raise TargetError(f"no such file or folder: {given[: splits[0]]}")
	for at in splits:
		path, reason = given[:at], given[at + 1 :].strip()
		if path and reason and os.path.lexists(root / path):
			return path, reason
	raise TargetError(f"--leave-out needs a reason, as PATH=REASON: {given}")


def _git_candidates(root: Path, pick: str) -> dict[str, str]:
	"""List what git knows under a pick.

	Returns:
		Each path with the reason it cannot be read, or an empty string.
		Empty when the pick is ignored by git or is a repository of its
		own, which this one says nothing about.
	"""
	ignored = _git(root, "check-ignore", "-q", "--no-index", "--", _shown(pick))
	if ignored is not None and ignored.returncode == 0:
		return {}
	found: dict[str, str] = {}
	where = ("-z", "--", _shown(pick))
	for entry in _git_output(root, "ls-files", "-s", *where).split(b"\0"):
		facts, _, name = entry.partition(b"\t")
		if name:
			is_module = facts.startswith(b"160000 ")
			found[os.fsdecode(name)] = "submodule" if is_module else ""
	others = _git_output(
		root, "ls-files", "--others", "--exclude-standard", *where
	)
	for name in map(os.fsdecode, others.split(b"\0")):
		if name.endswith("/"):
			found.setdefault(name.rstrip("/"), "nested repository")
		elif name:
			found.setdefault(name, "")
	return {} if found.get(pick) else found


def _git_ignored(
	root: Path, pick: str, person: Mapping[str, bool], marks: _Marks
) -> list[Note]:
	"""Name what git ignores under a pick whose files git listed.

	Args:
		root: The repository.
		pick: The pick, relative to the root.
		person: The person's picks and exclusions.
		marks: Every decision, the person's included.

	Returns:
		The outermost ignored folders and files. Those under a nearer pick
		are left to that pick, and those decided against are already named
		as excluded.
	"""
	# Without `--no-empty-directory`, which also drops ignored files that
	# share a folder with a nested repository.
	listed = _git_output(
		root,
		*("ls-files", "--others", "--ignored", "--exclude-standard"),
		*("--directory", "-z", "--", _shown(pick)),
	)
	names = {os.fsdecode(name) for name in listed.split(b"\0") if name}
	found: list[Note] = []
	for name in names:
		path = name.rstrip("/")
		# Git lists some folders and then their contents too.
		above = list(_ancestry(path))[1:]
		if (
			any(f"{folder}/" in names for folder in above)
			or not SKIPPED_FOLDERS.isdisjoint(path.split("/"))
			or _nearest(person, path) != pick
			or path == pick
			or not marks.covers(path)
		):
			continue
		has_pick = any(
			is_in and _is_within(other, path) for other, is_in in person.items()
		)
		rest = ", except what was picked in it" if has_pick else ""
		# A name that is not valid text could not be written to the report.
		shown = os.fsencode(name).decode("utf-8", "backslashreplace")
		found.append(Note(shown, f"ignored by git{rest}"))
	return found


def _by_prominence(note: Note) -> tuple[bool, int, str]:
	"""Sort key: folders first, then those nearest the root.

	Only the first few names of a long list are read, and a folder at the top
	usually stands for the most files.
	"""
	is_file = not note.path.endswith("/")
	return is_file, note.path.rstrip("/").count("/"), note.path


def _walk(root: Path, pick: str, marks: _Marks) -> dict[str, str]:
	"""List what is on disk under a pick, without following links.

	A folder decided against, or awaiting a decision, is not opened unless a
	decision lies inside it: a dependency folder can hold more files than the
	rest of the tree.

	Returns:
		Each file, or folder that was not opened, with the reason it cannot
		be read or an empty string. An unopened flagged folder is listed as
		a file inside it would be, so that it is flagged and not lost.
	"""
	if not (root / pick).is_dir():
		return {pick: ""}
	found: dict[str, str] = {}
	waiting = [pick]
	while waiting:
		folder = waiting.pop()
		try:
			entries = list(os.scandir(root / folder))
		except OSError:
			found[folder] = "unreadable"
			continue
		for entry in entries:
			path = f"{folder}/{entry.name}" if folder else entry.name
			hidden = marks.hidden_folder(folder) if folder else None
			if hidden is not None and marks.covers(folder):
				found[hidden] = "hidden folder"
			if not entry.is_dir(follow_symlinks=False):
				if hidden is None or path in marks.included:
					found[path] = ""
			elif entry.name in SKIPPED_FOLDERS:
				continue
			elif marks.has_beneath(path) or marks.included.get(path):
				waiting.append(path)
			elif not marks.covers(path):
				continue
			elif marks.hidden_folder(path) is not None:
				found[marks.hidden_folder(path) or path] = "hidden folder"
			elif marks.flagged_folder(f"{path}/x") is not None:
				found[f"{path}/x"] = ""
			else:
				waiting.append(path)
	return found


def _inspect(root: Path, path: str) -> SourceFile | Note:
	"""Count a file's lines, or say why it cannot be reviewed."""
	try:
		# The lists of files hold one path per line.
		if len(path.splitlines()) > 1 or path != path.splitlines()[0]:
			return Note(path, "unsupported name")
		path.encode()
	except UnicodeEncodeError:
		readable = os.fsencode(path).decode("utf-8", "backslashreplace")
		return Note(readable, "unsupported name")
	full = root / path
	if full.is_symlink():
		if not Path(os.path.realpath(full)).is_relative_to(root):
			return Note(path, "link outside the root")
		if full.is_dir():
			return Note(path, "link to a folder")
	try:
		if not stat.S_ISREG(full.stat().st_mode):
			return Note(path, "not a regular file")
		body = full.read_bytes()
	except (FileNotFoundError, NotADirectoryError):
		return Note(path, "missing from disk")
	except OSError:
		return Note(path, "unreadable")
	if b"\0" in body[:BINARY_PROBE]:
		return Note(path, "binary")
	is_cut = bool(body) and not body.endswith(b"\n")
	return SourceFile(path, body.count(b"\n") + is_cut)


def _flag(root: Path, folder: str) -> Note:
	"""Say why a folder looks like dependencies or build output."""
	parent, _, name = folder.rpartition("/")
	beside = [m for m in MANIFESTS if (root / parent / m).is_file()]
	suffix = f", beside {' and '.join(beside)}" if beside else ""
	return Note(folder, f"named {name}{suffix}")


def _choose_root(cwd: Path, picks: list[Path]) -> tuple[Path, bool]:
	"""Choose the root, and say whether it is a git repository."""
	folders = [path if path.is_dir() else path.parent for path in picks]
	common = Path(os.path.commonpath(folders))
	repository = _repository(common)
	if repository is not None:
		return repository, True
	return (cwd if common.is_relative_to(cwd) else common), False


def _head(root: Path) -> tuple[str, str]:
	"""The repository's commit, in full and as a run id's suffix."""
	full = _git(root, "rev-parse", "--verify", "-q", "HEAD")
	if full is None or full.returncode != 0:
		return "", "nocommit"
	short = _git_output(root, "rev-parse", "--short", "HEAD")
	return full.stdout.decode().strip(), short.decode().strip()


def measure(selection: Selection, home: Path | None = None) -> Measurement:
	"""Work out what a selection covers.

	Args:
		selection: What was picked, excluded and decided.
		home: The person's home directory, whose configuration applies;
			theirs when `None`.

	Returns:
		The files to review, and everything that is not reviewed with the
		reason.

	Raises:
		TargetError: If a path does not exist, two decisions contradict each
			other, the configuration is not valid, or nothing is left to
			review.
	"""
	if not selection.paths:
		raise TargetError("at least one --path is needed")
	cwd = _as_stored(selection.cwd.resolve())
	picks = [_locate(cwd, given) for given in selection.paths]
	excludes = [_locate(cwd, given) for given in selection.excludes]
	root, is_git = _choose_root(cwd, picks)
	settings = _settings(root, home if home is not None else Path.home())
	person = _person_marks(root, picks, excludes)
	marks = _marks(root, person, selection, settings.build_folders)

	candidates: dict[str, str] = {}
	git_ignored: list[Note] = []
	picked = [path for path, is_in in person.items() if is_in]
	for pick in picked:
		listed = _git_candidates(root, pick) if is_git else {}
		if listed:
			git_ignored += _git_ignored(root, pick, person, marks)
		else:
			listed = _walk(root, pick, marks)
		# A repository found under one pick may be a pick of its own.
		candidates |= {
			path: reason
			for path, reason in listed.items()
			if not (reason and path != pick and person.get(path))
		}

	files: list[SourceFile] = []
	left_out: list[Note] = []
	flagged: set[str] = set()
	ignoring: set[str] = set()
	for path, reason in sorted(candidates.items()):
		if not marks.covers(path) or OUTPUT_DIR in path.split("/"):
			continue
		ignored = [p for p in settings.ignored if _matches(p, path)]
		if ignored:
			ignoring.update(ignored)
			continue
		folder = marks.flagged_folder(path)
		if folder is not None:
			flagged.add(folder)
			continue
		seen = Note(path, reason) if reason else _inspect(root, path)
		if isinstance(seen, Note):
			left_out.append(seen)
		else:
			files.append(seen)
	if not files and not flagged:
		why = "".join(f"; {n.path}: {n.reason}" for n in left_out[:3])
		raise TargetError(f"nothing to review in what was picked{why}")

	by_config = tuple(
		Exclusion(pattern, "config", "ignored by configuration")
		for pattern in settings.ignored
		if pattern in ignoring
	)
	head, suffix = _head(root) if is_git else ("", "nogit")
	return Measurement(
		root=root,
		is_git=is_git,
		head=head,
		run_suffix=suffix,
		paths=tuple(_shown(path) for path in picked),
		excluded=marks.excluded + by_config,
		files=tuple(files),
		flagged=tuple(_flag(root, folder) for folder in sorted(flagged)),
		left_out=tuple(left_out),
		git_ignored=tuple(sorted(git_ignored, key=_by_prominence)),
	)


def divide(
	measured: Measurement, parts: Mapping[str, tuple[str, ...]]
) -> dict[str, tuple[str, ...]]:
	"""Give every file of a target to exactly one part.

	Args:
		measured: The target.
		parts: Files and folders by part id, relative to the root. The
			nearest one decides, so one part can take a folder and another
			a folder inside it.

	Returns:
		Each part's files, in the order of `parts`.

	Raises:
		TargetError: If a folder is still to be decided on, an id is not
			`P1`, `P2` and so on, a path is in two parts or gives its part
			no file, or a file is in no part.
	"""
	if measured.flagged:
		waiting = ", ".join(note.path for note in measured.flagged)
		raise TargetError(f"decide on these first: {waiting}")
	owners: dict[str, str] = {}
	for part, given in parts.items():
		if not PART_ID.fullmatch(part):
			raise TargetError(f"a part name must be P1, P2, ...: {part!r}")
		for entry in given:
			path = _relative(measured.root / entry, measured.root)
			if path in owners:
				raise TargetError(f"in more than one part: {_shown(path)}")
			owners[path] = part
	divided: dict[str, list[str]] = {part: [] for part in parts}
	used: set[str] = set()
	missing: list[str] = []
	for file in measured.files:
		nearest = _nearest(owners, file.path)
		if nearest is None:
			missing.append(file.path)
			continue
		used.add(nearest)
		divided[owners[nearest]].append(file.path)
	for path in owners:
		if path in used:
			continue
		if any(_is_within(file.path, path) for file in measured.files):
			raise TargetError(f"other parts take all of: {_shown(path)}")
		raise TargetError(f"matches no file in scope: {_shown(path)}")
	if missing:
		more = f" and {len(missing) - 1} more" if len(missing) > 1 else ""
		raise TargetError(f"not in any part: {missing[0]}{more}")
	return {part: tuple(files) for part, files in divided.items()}


def _write_parts(
	run_dir: Path, measured: Measurement, divided: Mapping[str, tuple[str, ...]]
) -> None:
	"""Write the parts, the scope and what is not reviewed into a run directory.

	Raises:
		TargetError: If there is no such directory.
	"""
	if not run_dir.is_dir():
		raise TargetError(f"no such run directory: {run_dir}")
	for name, notes in (
		("left_out.jsonl", measured.left_out),
		("git_ignored.jsonl", measured.git_ignored),
	):
		text = "".join(
			json.dumps({"path": note.path, "reason": note.reason}) + "\n"
			for note in notes
		)
		(run_dir / name).write_text(text, encoding="utf-8")
	folder = run_dir / "parts"
	folder.mkdir(exist_ok=True)
	lists = {folder / f"{part}.txt": files for part, files in divided.items()}
	lists[run_dir / "scope.txt"] = tuple(file.path for file in measured.files)
	for path, files in lists.items():
		path.write_text("".join(f"{f}\n" for f in files), encoding="utf-8")


def _totals(files: tuple[SourceFile, ...]) -> list[dict[str, object]]:
	"""Files and lines for each folder, with everything beneath it."""
	counts: dict[str, list[int]] = {}
	for file in files:
		for folder in _ancestry(file.path.rpartition("/")[0]):
			count = counts.setdefault(folder, [0, 0])
			count[0] += 1
			count[1] += file.lines
	return [
		{"path": _shown(path), "files": count[0], "lines": count[1]}
		for path, count in sorted(counts.items())
	]


def _digest(measured: Measurement) -> str:
	"""Identify a set of files, to tell whether it is still the same one."""
	names = "\n".join(file.path for file in measured.files)
	return hashlib.sha256(names.encode()).hexdigest()[:12]


def _describe(measured: Measurement) -> dict[str, object]:
	"""A measurement as `measure` prints it."""
	files = [{"path": f.path, "lines": f.lines} for f in measured.files]
	left_out = [{"path": n.path, "reason": n.reason} for n in measured.left_out]
	git_ignored = [
		{"path": n.path, "reason": n.reason} for n in measured.git_ignored
	]
	return {
		"root": str(measured.root),
		"is_git": measured.is_git,
		"head": measured.head,
		"run_suffix": measured.run_suffix,
		"paths": measured.paths,
		"excluded": [
			{"path": e.path, "by": e.by, "reason": e.reason}
			for e in measured.excluded
		],
		"flagged": [
			{"path": n.path, "reason": n.reason} for n in measured.flagged
		],
		"total": {
			"files": len(files),
			"lines": sum(file.lines for file in measured.files),
		},
		"directories": _totals(measured.files),
		"files_listed": min(len(files), LIST_LIMIT),
		"files": files[:LIST_LIMIT],
		"left_out_total": len(left_out),
		"left_out_listed": min(len(left_out), LIST_LIMIT),
		"left_out": left_out[:LIST_LIMIT],
		"git_ignored_total": len(git_ignored),
		"git_ignored_listed": min(len(git_ignored), LIST_LIMIT),
		"git_ignored": git_ignored[:LIST_LIMIT],
	}


def _print_json(value: Mapping[str, object]) -> None:
	"""Print an object with each list entry on a line of its own.

	One line would be cut by a reader's length limit, and full indentation
	would triple the size of a long file list.
	"""
	fields: list[str] = []
	for key, item in value.items():
		if isinstance(item, list) and item:
			entries = cast("list[object]", item)
			body = ",\n  ".join(json.dumps(entry) for entry in entries)
			fields.append(f"{json.dumps(key)}: [\n  {body}]")
		else:
			fields.append(f"{json.dumps(key)}: {json.dumps(item)}")
	sys.stdout.write("{" + ",\n ".join(fields) + "}\n")


def _parser() -> argparse.ArgumentParser:
	"""The command line, as the module's documentation describes it."""
	common = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
	common.add_argument("--cwd", type=Path, required=True)
	for flag in ("--path", "--exclude", "--keep", "--leave-out"):
		common.add_argument(flag, action="append", default=[])
	parser = argparse.ArgumentParser(prog="target.py", allow_abbrev=False)
	commands = parser.add_subparsers(dest="command", required=True)
	commands.add_parser("measure", parents=[common], allow_abbrev=False)
	split = commands.add_parser("divide", parents=[common], allow_abbrev=False)
	split.add_argument("--part", action="append", default=[], required=True)
	split.add_argument("--scope")
	split.add_argument("--write", type=Path)
	return parser


def _parts(given: list[str]) -> dict[str, tuple[str, ...]]:
	"""Group `ID=PATH` arguments by part."""
	parts: dict[str, tuple[str, ...]] = {}
	for item in given:
		part, _, path = item.partition("=")
		if not path:
			raise TargetError(f"--part needs a path, as P1=PATH: {item}")
		parts[part] = (*parts.get(part, ()), path)
	return parts


def main(argv: list[str]) -> int:
	"""Command-line entry point.

	Args:
		argv: The arguments after the program name.

	Returns:
		0 on success, 1 on a selection or division that cannot be used. Bad
		usage exits with 2.
	"""
	if argv == ["--self-test"]:
		return _self_test()
	args = _parser().parse_args(argv)
	try:
		measured = measure(
			Selection(
				cwd=args.cwd,
				paths=tuple(args.path),
				excludes=tuple(args.exclude),
				keeps=tuple(args.keep),
				leave_outs=tuple(args.leave_out),
			)
		)
		if args.command == "measure":
			_print_json(_describe(measured))
			return 0
		divided = divide(measured, _parts(args.part))
		if args.write is not None:
			if args.scope is None:
				raise TargetError("--write needs the --scope that a check gave")
			if args.scope != _digest(measured):
				raise TargetError(
					"the files have changed since they were checked; "
					"measure and confirm again"
				)
			_write_parts(args.write, measured, divided)
	except (OSError, TargetError) as error:
		sys.stderr.write(f"target: {error}\n")
		return 1
	lines = {file.path: file.lines for file in measured.files}
	parts = [
		{"id": part, "files": len(files), "lines": sum(lines[f] for f in files)}
		for part, files in divided.items()
	]
	_print_json({"scope": _digest(measured), "parts": parts})
	return 0


def _expect(condition: bool, message: str) -> None:
	"""Fail a self-test case; unlike `assert`, it survives `python -O`."""
	if not condition:
		raise AssertionError(message)


def _refused(call: Callable[[], object], text: str) -> None:
	"""Fail a self-test case unless `call` is refused with `text`."""
	try:
		call()
	except TargetError as error:
		_expect(text in str(error), f"wanted {text!r}, got {str(error)!r}")
		return
	raise AssertionError(f"accepted, but wanted: {text}")


def _make(folder: Path, files: Mapping[str, str | bytes]) -> None:
	"""Create files, and the folders they need, for a self-test case."""
	for name, body in files.items():
		path = folder / name
		path.parent.mkdir(parents=True, exist_ok=True)
		path.write_bytes(body if isinstance(body, bytes) else body.encode())


def _init(folder: Path, *, commit: bool = False) -> None:
	"""Make `folder` a repository, with what it holds staged."""
	who = ("-c", "user.name=t", "-c", "user.email=t@example.invalid")
	steps = [("init", "-q", "--template="), ("add", "-A")]
	if commit:
		steps.append((*who, "commit", "-q", "-m", "x"))
	for step in steps:
		subprocess.run(["git", "-C", str(folder), *step], check=True)


def _paths(measured: Measurement) -> list[str]:
	"""The paths of the files a measurement covers."""
	return [file.path for file in measured.files]


def _reasons(measured: Measurement) -> dict[str, str]:
	"""Why each path was left out."""
	return {note.path: note.reason for note in measured.left_out}


def _repository_cases(base: Path, home: Path) -> None:
	"""Self-test cases for a target inside a git repository."""
	repo = base / "repo"
	_make(
		repo,
		{
			".gitignore": "ignored/\n",
			"src/a.py": "1\n2\n",
			"src/gone.py": "x\n",
			"src/logo.png": b"\x89PNG\x00\x01",
			"lib/k/one.py": "1",
			"lib/k/two.py": "1\n",
			"lib/z.py": "",
			"target/t.rs": "1\n",
			"Cargo.toml": "",
		},
	)
	_init(repo, commit=True)
	(repo / "src/gone.py").unlink()
	_make(repo, {"src/new.py": "1\n", "ignored/x.py": "1\n"})

	def pick(
		*paths: str, cwd: Path = repo, **more: tuple[str, ...]
	) -> Measurement:
		return measure(Selection(cwd, paths, **more), home)

	one = pick("src/a.py")
	_expect(_paths(one) == ["src/a.py"], "one file is the whole target")
	_expect(one.files[0].lines == 2, "lines are miscounted")
	_expect(one.root == repo.resolve(), "the root is not the repository")
	_expect(one.head.startswith(one.run_suffix), "the suffix is not the head")
	_expect(bool(one.run_suffix), "no head in a repository with a commit")

	# Uncommitted files are part of the code as it stands. What cannot be
	# read as source is named, since a silent gap would look like coverage.
	src = pick("src")
	_expect(_paths(src) == ["src/a.py", "src/new.py"], "src is misread")
	_expect(
		_reasons(src)
		== {"src/gone.py": "missing from disk", "src/logo.png": "binary"},
		"left-out files are not named",
	)

	# The person's own pick wins over git's ignore rules.
	_expect(_paths(pick("ignored")) == ["ignored/x.py"], "a pick was ignored")
	_expect("ignored/x.py" not in _paths(pick(".")), "an ignored file came in")

	# The nearest mark decides, in both directions.
	near = pick("lib", "lib/k/one.py", excludes=("lib/k",))
	_expect(_paths(near) == ["lib/k/one.py", "lib/z.py"], "nearest mark lost")
	_expect(near.files[0].lines == 1, "an unterminated line is not counted")
	_expect(
		near.excluded
		== (Exclusion("lib/k", "person", "excluded by the person"),),
		"the exclusion is not recorded",
	)

	# A likely build folder waits for a decision: neither reviewed nor lost.
	whole = pick(".")
	_expect(
		whole.flagged == (Note("target", "named target, beside Cargo.toml"),),
		"a build folder is not flagged",
	)
	_expect("target/t.rs" not in _paths(whole), "a flagged folder came in")
	_expect("target/t.rs" in _paths(pick("target")), "a picked one was dropped")
	kept = pick(".", keeps=("target",))
	_expect("target/t.rs" in _paths(kept), "a kept folder stayed out")
	_expect(not kept.flagged, "a kept folder is still flagged")
	left = pick(".", leave_outs=("target=build output",))
	_expect(not left.flagged, "a left-out folder is still flagged")
	_expect(
		left.excluded == (Exclusion("target", "agent", "build output"),),
		"the agent's decision is not recorded",
	)

	# Its paths start from the root, wherever the session is; and one
	# decision settles a folder with others like it inside.
	_make(repo, {"target/build/o.rs": "1\n"})
	inner = pick("..", cwd=repo / "src")
	_expect(
		[note.path for note in inner.flagged] == ["target"],
		"not the outermost build folder",
	)
	inner = pick("..", cwd=repo / "src", leave_outs=("target=output",))
	_expect(not inner.flagged, "the agent's path did not start at the root")

	_make(repo, {f"{OUTPUT_DIR}/r/report.html": "x\n"})
	_expect(OUTPUT_DIR not in str(pick(".")), "our output is in scope")

	# The agent decides only where the person has not.
	_refused(
		lambda: pick("target", leave_outs=("target=x",)),
		"decided twice: target",
	)
	_refused(
		lambda: pick("src", keeps=("target",)), "not in what was picked: target"
	)
	_refused(lambda: pick("src", leave_outs=("src/a.py",)), "needs a reason")
	_refused(lambda: pick("src", leave_outs=("src/no=x",)), "no such file")

	# Relative paths start from the session's directory, not the root.
	inner = pick("../lib/z.py", cwd=repo / "src")
	_expect(_paths(inner) == ["lib/z.py"], "a relative path is misplaced")

	_refused(lambda: pick("nope"), "no such file or folder: nope")
	_refused(lambda: pick("src", excludes=("nope",)), "no such file or folder")
	_refused(
		lambda: pick("src", excludes=("src",)), "both picked and excluded: src"
	)
	_refused(lambda: pick("src/logo.png"), "nothing to review")
	_refused(lambda: pick(), "at least one --path")

	fresh = base / "fresh"
	_make(fresh, {"a.py": "1\n"})
	_init(fresh)
	unborn = pick("a.py", cwd=fresh)
	_expect(unborn.run_suffix == "nocommit", "no commit is not said")
	_expect(unborn.head == "", "a head without a commit")


def _git_ignored_cases(base: Path, home: Path) -> None:
	"""Self-test cases for naming what git ignores in a picked folder."""
	repo = base / "skips"
	_make(
		repo,
		{
			".gitignore": "node_modules/\n__pycache__/\n*.log\nout/\n",
			"src/a.py": "1\n",
			"out/kept.py": "1\n",
		},
	)
	_init(repo)
	subprocess.run(
		["git", "-C", str(repo), "add", "-f", "out/kept.py"], check=True
	)
	_make(
		repo,
		{
			"src/x.log": "1\n",
			"src/deep/__pycache__/m.pyc": "1\n",
			"logs/1.log": "1\n",
			"node_modules/m/i.js": "1\n",
			"node_modules/n/i.js": "1\n",
			"out/made.py": "1\n",
			f"{OUTPUT_DIR}/r/x.log": "1\n",
		},
	)

	def skipped(*paths: str, **more: tuple[str, ...]) -> list[str]:
		"""The paths named as ignored by git for a selection."""
		got = measure(Selection(repo, paths, **more), home)
		return [note.path for note in got.git_ignored]

	# A whole folder is one entry, though git also lists what is in some of
	# them; the folders nearest the root come first. A tracked file is
	# reviewed whatever the rules say, so its folder is not named whole.
	everything = ["logs/", "node_modules/", "src/deep/"]
	everything += ["out/made.py", "src/x.log"]
	_expect(skipped(".") == everything, f"ignored: {skipped('.')}")
	_expect(skipped("src") == ["src/deep/", "src/x.log"], "not only the pick")
	_expect(skipped("src/a.py") == [], "a file has nothing beneath it")

	# What the person picked is reviewed, so it is not named as skipped.
	_expect(skipped("node_modules") == [], "a pick is named as skipped")
	_expect(
		skipped(".", "node_modules", "src/x.log", "logs")
		== ["src/deep/", "out/made.py"],
		"a pick beside a wider one is named as skipped",
	)
	got = measure(Selection(repo, (".", "node_modules/m")), home)
	_expect("node_modules/m/i.js" in _paths(got), "a pick was not reviewed")
	_expect(
		Note("node_modules/", "ignored by git, except what was picked in it")
		in got.git_ignored,
		"the rest of a folder with a pick in it is not named",
	)

	# What was decided against is already named as excluded.
	_expect(
		skipped(".", excludes=("src", "logs"))
		== ["node_modules/", "out/made.py"],
		"an exclusion is named twice",
	)
	_expect(
		skipped(".", leave_outs=("src=x",))
		== ["logs/", "node_modules/", "out/made.py"],
		"the agent's exclusion is named twice",
	)


def _name_and_link_cases(base: Path, home: Path) -> None:
	"""Self-test cases for awkward names, links and nested repositories."""
	names = [
		"$x.py",
		"'q'.py",
		"*.py",
		":(top)y.py",
		"a b.py",
		"-dash.py",
		"é.py",
	]
	for is_git in (True, False):
		folder = base / f"names-{is_git}"
		_make(folder, {f"d/{name}": "1\n" for name in names})
		_make(folder, {"d/two\nlines.py": "1\n", "d/u\u2028.py": "1\n"})
		if is_git:
			_init(folder)
		got = measure(Selection(folder, ("d",)), home)
		_expect(
			sorted(_paths(got)) == sorted(f"d/{name}" for name in names),
			f"names are damaged, git={is_git}: {_paths(got)}",
		)
		# The lists hold one path per line, so this name cannot be written.
		_expect(
			_reasons(got)
			== {
				"d/two\nlines.py": "unsupported name",
				"d/u\u2028.py": "unsupported name",
			},
			"a name with a line break is not refused",
		)
		# A pick is a name, never a pattern.
		star = measure(Selection(folder, ("d/*.py",)), home)
		_expect(_paths(star) == ["d/*.py"], "a name was read as a pattern")

		links = base / f"links-{is_git}"
		_make(links, {"d/a.py": "1\n", "e.py": "1\n"})
		(links / "d/loop").symlink_to(links / "d")
		(links / "d/out.py").symlink_to(home / "elsewhere.py")
		(links / "d/in.py").symlink_to(links / "e.py")
		_make(home, {"elsewhere.py": "secret\n"})
		if is_git:
			_init(links)
		got = measure(Selection(links, ("d",)), home)
		_expect(_paths(got) == ["d/a.py", "d/in.py"], "links are misread")
		_expect(
			_reasons(got)
			== {
				"d/loop": "link to a folder",
				"d/out.py": "link outside the root",
			},
			f"links are not explained: {_reasons(got)}",
		)

		# A pick through a link is the same pick.
		via = base / f"via-{is_git}"
		via.symlink_to(links)
		got = measure(Selection(via, ("d/a.py",)), home)
		_expect(_paths(got) == ["d/a.py"], "a linked parent changed the path")
		_expect(got.root == links.resolve(), "a linked parent moved the root")

	outer = base / "outer"
	_make(outer, {"a.py": "1\n", "sub/b.py": "1\n", "loose/c.py": "1\n"})
	_init(outer / "sub", commit=True)
	_init(outer / "loose", commit=True)
	subprocess.run(
		["git", "-C", str(outer), "init", "-q", "--template="], check=True
	)
	head = measure(Selection(outer / "sub", ("b.py",)), home).head
	subprocess.run(
		["git", "-C", str(outer), "update-index", "--add", "--cacheinfo"]
		+ [f"160000,{head},sub"],
		check=True,
	)
	got = measure(Selection(outer, (".",)), home)
	_expect(_paths(got) == ["a.py"], "a nested repository was read")
	_expect(
		_reasons(got) == {"sub": "submodule", "loose": "nested repository"},
		f"nested repositories are not named: {_reasons(got)}",
	)
	# Unless the person asks for one: their pick is always reviewed.
	got = measure(Selection(outer, (".", "sub", "loose")), home)
	_expect(
		_paths(got) == ["a.py", "loose/c.py", "sub/b.py"],
		f"a picked repository was left out: {_paths(got)}",
	)
	_expect(not got.left_out, "a reviewed repository is listed as left out")


def _plain_cases(base: Path, home: Path) -> None:
	"""Self-test cases for the root, and for code with no repository."""
	plain = base / "plain"
	_make(
		plain,
		{
			"one/x.py": "1\n",
			"one/.cache/c.py": "1\n",
			"one/node_modules/m/i.js": "1\n",
			"two/y.py": "1\n",
		},
	)
	got = measure(Selection(plain, ("one",)), home)
	_expect(_paths(got) == ["one/x.py"], f"a plain folder: {_paths(got)}")
	_expect(not got.is_git and got.run_suffix == "nogit", "git was assumed")
	_expect(got.root == plain.resolve(), "the session's directory is the root")
	_expect(
		got.flagged == (Note("one/node_modules", "named node_modules"),),
		"dependencies are not flagged without git",
	)
	_expect(
		_reasons(got) == {"one/.cache": "hidden folder"},
		"a hidden folder is not named",
	)
	hidden = measure(Selection(plain, ("one/.cache",)), home)
	_expect(_paths(hidden) == ["one/.cache/c.py"], "a hidden pick was dropped")

	# A decision inside a hidden folder reaches only what it names: an
	# exclusion must never widen the review.
	_make(plain, {"one/.cache/big/b.py": "1\n"})
	for more in (
		{"excludes": ("one/.cache/big",)},
		{"paths": ("one/.cache/big",)},
	):
		chosen = Selection(
			plain, ("one", *more.get("paths", ())), more.get("excludes", ())
		)
		got = measure(chosen, home)
		_expect("one/.cache/c.py" not in _paths(got), "a hidden file came in")
		_expect(
			("one/.cache/big/b.py" in _paths(got)) == ("paths" in more),
			"a pick inside a hidden folder is misread",
		)
		_expect(
			_reasons(got) == {"one/.cache": "hidden folder"},
			"a hidden folder went unnamed",
		)

	# Outside the session's directory, the root is the folder that holds
	# every pick, so reviewers are not let into anything wider.
	away = base / "away"
	away.mkdir()
	both = tuple(str(plain / name) for name in ("one/x.py", "two"))
	got = measure(Selection(away, both), home)
	_expect(got.root == plain.resolve(), "the root is not the common folder")
	_expect(got.paths == ("one/x.py", "two"), "picks are not root-relative")
	got = measure(Selection(away, (str(plain / "one"),)), home)
	_expect(got.root == (plain / "one").resolve(), "a lone folder is the root")
	_expect(got.paths == (".",), "the root is not written as a dot")

	# Without the git program a repository is read as a plain folder.
	repo = base / "repo"
	search = os.environ["PATH"]
	os.environ["PATH"] = str(away)
	try:
		got = measure(Selection(repo, ("src",)), home)
	finally:
		os.environ["PATH"] = search
	_expect(got.run_suffix == "nogit", "git was found on an empty PATH")
	_expect(_paths(got) == ["src/a.py", "src/new.py"], "not read without git")

	# Our own output is never reviewed, nor mentioned as a gap.
	_make(plain, {f"{OUTPUT_DIR}/r/report.html": "x\n"})
	got = measure(Selection(plain, (".",)), home)
	_expect(OUTPUT_DIR not in str(got), "the output folder is in scope")


def _config_cases(base: Path, home: Path) -> None:
	"""Self-test cases for the configuration's part in a selection."""
	for is_git in (True, False):
		folder = base / f"config-{is_git}"
		_make(
			folder,
			{
				"gen/a.py": "1\n",
				"gen/deep/b.py": "1\n",
				"genuine.py": "1\n",
				"src/c_pb2.py": "1\n",
				"src/d.py": "1\n",
				"made/e.py": "1\n",
			},
		)
		if is_git:
			_init(folder)
		# A plain entry covers a folder, not names that begin like it; a
		# pattern's star crosses folders, as it does for git.
		_make(
			folder,
			{
				".claude/adversarial-review.toml": (
					'[ignore]\npaths = ["gen/", "*_pb2.py", "unused"]\n'
					'[path]\nbuild_folders = ["made"]\n'
				)
			},
		)
		got = measure(Selection(folder, (".",)), home)
		_expect(
			[p for p in _paths(got) if not p.startswith(".claude")]
			== ["genuine.py", "src/d.py"],
			f"ignored paths, git={is_git}: {_paths(got)}",
		)
		_expect(
			got.excluded
			== (
				Exclusion("gen", "config", "ignored by configuration"),
				Exclusion("*_pb2.py", "config", "ignored by configuration"),
			),
			"configuration's exclusions are not recorded",
		)
		_expect(
			got.flagged == (Note("made", "named made"),),
			"the project's folder names do not replace the shipped ones",
		)

	# A later layer replaces an earlier one's list, and the person's own
	# defaults apply where the project says nothing.
	local = base / "config-False/.claude/adversarial-review.local.toml"
	local.write_text('[ignore]\npaths = ["src"]\n', encoding="utf-8")
	got = measure(Selection(base / "config-False", ("gen", "src")), home)
	_expect(_paths(got) == ["gen/a.py", "gen/deep/b.py"], "layers were merged")
	_make(
		home, {".claude/adversarial-review.toml": '[ignore]\npaths = ["one"]\n'}
	)
	got = measure(Selection(base / "plain", ("one/x.py", "two")), home)
	_expect(_paths(got) == ["two/y.py"], "the person's defaults are not read")

	# A bad file is named rather than skipped.
	local.write_text('[ignore]\npaths = [":(glob)x"]\n', encoding="utf-8")
	chosen = Selection(base / "config-False", ("src",))
	_refused(lambda: measure(chosen, home), "':(glob)x'")
	local.write_text("[ignore\n", encoding="utf-8")
	_refused(lambda: measure(chosen, home), "adversarial-review.local.toml")
	local.write_text("[ignore]\npaths = 3\n", encoding="utf-8")
	_refused(lambda: measure(chosen, home), "ignore.paths")


def _case_cases(base: Path, home: Path) -> None:
	"""Self-test cases where the disk matches names without regard to case."""
	repo = base / "repo"
	if not (repo / "SRC").exists():
		return
	# Taken as typed, the exclusion would silently match nothing.
	got = measure(Selection(repo, ("src",), ("SRC/NEW.py",)), home)
	_expect(_paths(got) == ["src/a.py"], "case hid an exclusion")


def _divide_cases(base: Path, home: Path) -> None:
	"""Self-test cases for `divide`."""
	folder = base / "divide"
	_make(
		folder,
		{
			"src/a.py": "1\n",
			"src/big/b.py": "1\n",
			"src/big/c.py": "1\n",
			"lib/c.py": "1\n",
			"build/d.py": "1\n",
		},
	)
	whole = measure(Selection(folder, (".",), keeps=("build",)), home)

	# The nearest entry decides, so a part can be the rest of a folder.
	got = divide(
		whole, {"P1": ("src", "lib/c.py", "build/"), "P2": ("src/big",)}
	)
	_expect(
		got
		== {
			"P1": ("build/d.py", "lib/c.py", "src/a.py"),
			"P2": ("src/big/b.py", "src/big/c.py"),
		},
		f"a nested part is misread: {got}",
	)
	_expect(
		len(divide(whole, {"P1": (".",)})["P1"]) == len(whole.files), "root"
	)

	# Anything that would drop a file or review it twice is refused.
	_refused(
		lambda: divide(whole, {"P1": ("src", "build")}),
		"not in any part: lib/c.py",
	)
	_refused(
		lambda: divide(whole, {"P1": (".", "src"), "P2": ("src",)}),
		"in more than one part: src",
	)
	_refused(
		lambda: divide(whole, {"P1": (".",), "P2": ("nope",)}),
		"matches no file in scope: nope",
	)
	_refused(
		lambda: divide(whole, {"P1": (".",), "../x": ("src",)}), "part name"
	)
	_refused(
		lambda: divide(whole, {"P1": ("src",), "P2": ("src/a.py", "src/big")}),
		"other parts take all of: src",
	)
	undecided = measure(Selection(folder, (".",)), home)
	_refused(
		lambda: divide(undecided, {"P1": (".",)}),
		"decide on these first: build",
	)


def _run(*argv: str) -> tuple[int, str, str]:
	"""Run the command line, returning its status, output and errors."""
	out, err = io.StringIO(), io.StringIO()
	with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
		code = main(list(argv))
	return code, out.getvalue(), err.getvalue()


def _command_cases(base: Path) -> None:
	"""Self-test cases for the command line."""
	folder = base / "divide"
	where = ("--cwd", str(folder), "--path", ".", "--leave-out", "build=x=y")
	code, out, _ = _run("measure", *where)
	got = json.loads(out)
	_expect(code == 0, "measure failed")
	_expect(
		got["files"][0] == {"path": "lib/c.py", "lines": 1}, "files misprinted"
	)
	_expect(got["total"] == {"files": 4, "lines": 4}, "the total is wrong")
	# Folder totals include what is beneath, since a part is a whole folder.
	_expect(
		{"path": "src", "files": 3, "lines": 3} in got["directories"],
		"a folder's total leaves out its subfolders",
	)
	_expect(
		got["excluded"] == [{"path": "build", "by": "agent", "reason": "x=y"}],
		"exclusions misprinted",
	)

	# A long list is cut, and says so: it must not look complete.
	few = measure(Selection(folder, ("src",)))
	names = [f"f{n:04}.py" for n in range(LIST_LIMIT + 1)]
	many = replace(few, files=tuple(SourceFile(name, 1) for name in names))
	cut = _describe(many)
	_expect(len(cast("list[object]", cut["files"])) == LIST_LIMIT, "not cut")
	_expect(cut["files_listed"] == LIST_LIMIT, "the cut is not said")
	_expect(
		cut["total"] == {"files": len(names), "lines": len(names)},
		"the cut changed the total",
	)

	many = replace(few, git_ignored=tuple(Note(name, "x") for name in names))
	cut = _describe(many)
	_expect(
		len(cast("list[object]", cut["git_ignored"])) == LIST_LIMIT
		and cut["git_ignored_listed"] == LIST_LIMIT
		and cut["git_ignored_total"] == len(names),
		"a long list of ignored paths is not cut, or not said to be",
	)

	# Checking writes nothing; writing covers the scope exactly.
	run = base / "run"
	run.mkdir()
	split = (*where, "--part", "P1=src", "--part", "P2=lib")
	code, out, _ = _run("divide", *split)
	_expect(
		json.loads(out)["parts"][0] == {"id": "P1", "files": 3, "lines": 3},
		"the division is misprinted",
	)
	_expect(not list(run.iterdir()), "a check wrote files")
	agreed = ("--scope", json.loads(out)["scope"], "--write", str(run))
	_make(folder, {"src/logo.png": b"\0"})
	_make(folder, {".hidden/h.py": "1\n"})

	# What the person confirmed is what is reviewed: a file that has come or
	# gone since is a new question, even if the count is the same.
	(folder / "src/a.py").rename(folder / "src/a2.py")
	code, _, err = _run("divide", *split, *agreed)
	_expect(code == 1 and "files have changed" in err, "a changed scope passed")
	_expect(not list(run.iterdir()), "a refused write left files")
	(folder / "src/a2.py").rename(folder / "src/a.py")
	code, _, err = _run("divide", *split, "--write", str(run))
	_expect(code == 1 and "--scope" in err, "a write needed no check")

	code, _, err = _run("divide", *split, *agreed)
	_expect(code == 0, f"an unchanged scope was refused: {err}")
	left = (run / "left_out.jsonl").read_text(encoding="utf-8").splitlines()
	_expect(
		[json.loads(line) for line in left]
		== [
			{"path": ".hidden", "reason": "hidden folder"},
			{"path": "src/logo.png", "reason": "binary"},
		],
		"what was left out is not recorded",
	)
	_expect(
		(run / "git_ignored.jsonl").read_text(encoding="utf-8") == "",
		"something is ignored without git",
	)
	repo_run = base / "repo-run"
	repo_run.mkdir()
	split_repo = ("--cwd", str(base / "skips"), "--path", "src")
	split_repo += ("--part", "P1=src")
	_, out, _ = _run("divide", *split_repo)
	agreed_repo = ("--scope", json.loads(out)["scope"], "--write")
	_run("divide", *split_repo, *agreed_repo, str(repo_run))
	left = (repo_run / "git_ignored.jsonl").read_text(encoding="utf-8")
	_expect(
		[json.loads(line)["path"] for line in left.splitlines()]
		== ["src/deep/", "src/x.log"],
		"what git ignores is not recorded",
	)
	_expect(
		(repo_run / "left_out.jsonl").read_text(encoding="utf-8") == "",
		"ignored files are mixed with those that could not be read",
	)
	scope = (run / "scope.txt").read_text(encoding="utf-8").splitlines()
	listed = [
		line
		for part in ("P1", "P2")
		for line in (run / f"parts/{part}.txt")
		.read_text(encoding="utf-8")
		.splitlines()
	]
	_expect(sorted(listed) == scope, "the parts do not add up to the scope")

	# A mistake is one line and a status, not a traceback.
	code, out, err = _run("measure", "--cwd", str(folder), "--path", "nope")
	_expect(
		(code, out, err) == (1, "", "target: no such file or folder: nope\n"),
		"a mistake is not reported plainly",
	)
	code, _, err = _run("divide", *split, *agreed[:3], str(base / "absent"))
	_expect(code == 1 and "absent" in err, "a missing run folder was accepted")


def _self_test() -> int:
	"""Run the built-in cases.

	Returns:
		0 when every case passes; a failing case raises.
	"""
	# The person's git settings would sign the commits below, run their hooks
	# and add their ignore rules.
	os.environ |= {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
	with tempfile.TemporaryDirectory() as raw:
		base = Path(raw) / "work"
		home = Path(raw) / "home"
		home.mkdir()
		_repository_cases(base, home)
		_git_ignored_cases(base, home)
		_name_and_link_cases(base, home)
		_plain_cases(base, home)
		_config_cases(base, home)
		_case_cases(base, home)
		_divide_cases(base, home)
		_command_cases(base)
	sys.stdout.write("self-test passed\n")
	return 0


if __name__ == "__main__":
	raise SystemExit(main(sys.argv[1:]))
