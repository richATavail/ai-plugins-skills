# Settings in every worktree

Status: built, 2026-12-27; released in 0.19.0. Last of six steps from the first day's use (plan: D-1T3W, releases: D-FVP2). It goes on from
`2026-12-23-review-choices-design.md` and `2026-12-25-review-place-design.md`.

## Intent

Two settings did nothing, and nothing said so. Almost every review was of a linked worktree, where git does not carry a personal
`.claude/adversarial-review.local.toml`: governing documents and ignored paths were silently missing until it was copied by hand. And
`additionalDirectories` stood at the top level of Claude Code's `settings.json`, where it has no effect, instead of under `permissions`.

## The main checkout's personal file

- In a linked worktree the layers are: the defaults; the person's own file; the worktree's `adversarial-review.toml`; **the main checkout's
  `adversarial-review.local.toml`**; the worktree's own `.local.toml`; the arguments. Personal goes over shared, and near over far.
- Only the personal file. The shared one is tracked, so each worktree has it in the version it is at.
- Key by key, a list taking the place of a list, as between all other layers.
- It gives no more leave than before: like every file in a project it sets no `agents`, `programs`, `building` or `prices`, and for a review that a session
  starts neither model nor effort.
- Paths in it, such as those of documents, start from the worktree that is reviewed. One that is not there is told in the brief as today.
- Without a main checkout, as with a bare repository, and outside of git nothing changes. In the main checkout it is read once.
- `runs.place` goes by the main checkout already. It is not reported as doing nothing where it stands in that file.
- Everything that reads the layers has it: reviews, the terminal view's picker, the editor of `[pane]`, and the pane's `build_folders`, which `summary.ts` reads
  itself, asking git for the main checkout.

## Which file set what

- `review_run` `settings` gives `files`, those that were read, in order of weight, and `from`: for each value that is not a shipped default its key, such as
  `defaults.reviewer_effort`, and the file that had the last word. Of lists the last one counts whole, so it has one file.
- The skill does not read it out. It is for the question why something is as it is.

## Whether the copies may be read

- For an exact state the program looks for `~/.cache/adversarial-review`, or a folder above it, in `permissions.additionalDirectories` of Claude Code's settings files: those
  managed for the computer, the person's (`CLAUDE_CONFIG_DIR`, else `~/.claude`), the project's `settings.json` and `settings.local.json`, and the main checkout's
  `settings.local.json`.
- **`access` then says what was found**, in place of the same text each time: in which file the folder is allowed; or that it was not found in these files, and what the person can add where; and, where a
  file has `additionalDirectories` at its top level, that it does nothing there and belongs under `permissions`.
- **"Listed" and "not found", never "allowed" or "not allowed":** a project's file counts only for sessions that were started there, and a rule may deny what is listed, which is said. A session may be allowed otherwise, by `--add-dir`, a rule for `Read`, or its mode. So nothing is refused for it, and a
  start goes on.
- `settings` gives the same as `copies`, so that it can be asked before a review.
- The files are read and never written. Of what is in them only this is told. One that cannot be read is named as that.

## Steps

1. The main checkout's personal file. 2. Which file set what. 3. Whether the copies may be read. 4. Documents, and an independent review of this step.
Then, before the release of 0.19.0: a trial of steps 4 to 6 with real reviewers, whose cost is told and approved first.

## Tests

- A linked worktree: the file counts, below its own and over the shared one; not twice in the main checkout; a bare repository; no repository; a submodule; a damaged one is refused by its path.
- It gives no leave: `agents`, model and effort for a session; the pane's editor by a command stays refused.
- `from` for each layer, for a table from two files, and for nothing set.
- `build_folders` in the pane and the program alike.
- Each settings file, a folder above, `~/`, a similar name that is another folder, the top level, a damaged file, `CLAUDE_CONFIG_DIR`; no other content of the files in any answer.
- Settings and answers without any of it as before, but for the words of `access`.
