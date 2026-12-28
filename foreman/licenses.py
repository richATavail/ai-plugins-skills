#!/usr/bin/env python3
"""Writes the licenses of what the program is made of, for the zip that holds it.

    licenses.py <folder>

Most ask that their text goes with every copy. The folder gets `LIBRARIES.txt`,
for the libraries `cargo` brings, and `RUST.html`, which the Rust toolchain
keeps for its own. Fails when a library has no text to give.
"""

import json
import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent

# The systems the program is built for: `.github/workflows/foreman.yml`.
TARGETS = [
    f"{processor}-{system}"
    for system in ("apple-darwin", "unknown-linux-musl", "pc-windows-msvc")
    for processor in ("aarch64", "x86_64")
]

NAMED = re.compile(r"licen[sc]e|copying|copyright|notice", re.IGNORECASE)

# Libraries whose packages leave their license out, and the file here that has
# it, from the project each is part of.
SUPPLIED = {
    "block2": "objc2",
    "dispatch2": "objc2",
    "objc2": "objc2",
    "objc2-core-foundation": "objc2",
    "objc2-io-kit": "objc2",
    "objc2-encode": "objc2",
    "ratatui-termina": "ratatui",
    "vtparse": "wezterm",
    "wezterm-input-types": "wezterm",
}


def told(*command: str) -> str:
    """What a command prints; one that fails ends this too."""
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, cwd=HERE, text=True, encoding="utf-8").stdout


def libraries(target: str) -> dict[str, dict]:
    """The packages in the program as built for a system: not those that only build or test it."""
    data = json.loads(told("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target))
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    root = data["resolve"]["root"]
    found, waiting = set(), [root]
    while waiting:
        one = waiting.pop()
        if one in found:
            continue
        found.add(one)
        waiting += [
            needed["pkg"] for needed in nodes[one]["deps"]
            if any(kind["kind"] is None for kind in needed["dep_kinds"])
        ]
    if len(found) < 2:
        sys.exit(f"There are no libraries for {target}, which cannot be.")
    # Those without a source are of this repository, and under its license.
    return {one["id"]: one for one in data["packages"] if one["id"] in found and one["source"] is not None}


def texts(package: dict) -> list[str]:
    """What the package's own license files say, wherever in it they are."""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [
        one for one in sorted(folder.rglob("*"))
        if one.is_file() and NAMED.search(one.name) and one.suffix not in (".rs", ".c", ".h", ".py", ".sh")
    ]
    return [one.read_text(encoding="utf-8", errors="replace").strip() for one in files]


def main() -> None:
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    packages = {name: one for target in TARGETS for name, one in libraries(target).items()}
    users: dict[str, list[str]] = {}
    lines = [
        "The foreman program holds these libraries, each under its own license.",
        "The builds for Linux hold musl too, and all of them SQLite, which is in the",
        "public domain, and Rust's own library, whose licenses are in RUST.html.",
        "",
    ]
    for one in sorted(packages.values(), key=lambda one: (one["name"], one["version"])):
        found = texts(one)
        if not found and one["name"] in SUPPLIED:
            found = [(HERE / "licenses" / f"{SUPPLIED[one['name']]}.txt").read_text(encoding="utf-8").strip()]
        if not found:
            sys.exit(f"{one['name']} {one['version']} has no license text: add its project's to licenses/ and SUPPLIED.")
        lines.append(f"- {one['name']} {one['version']}: {one['license'] or 'see its text'}")
        for text in found:
            users.setdefault(text, []).append(one["name"])
    users[(HERE / "licenses" / "musl.txt").read_text(encoding="utf-8").strip()] = ["musl"]
    for text, names in sorted(users.items(), key=lambda pair: pair[1]):
        lines.append(f"\n{'=' * 72}\n{', '.join(dict.fromkeys(names))}\n{'=' * 72}\n\n{text}")
    (folder / "LIBRARIES.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    toolchain = pathlib.Path(told("rustc", "--print", "sysroot").strip())
    shutil.copyfile(toolchain / "share/doc/rust/COPYRIGHT-library.html", folder / "RUST.html")
    print(f"{len(packages)} libraries")


main()
