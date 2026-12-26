# What the Python scripts answered

`adversarial-review` was three Python scripts until 0.7.1. These files hold what they
answered, and the tests of the Rust program (`adversarial-review/tests/`) hold it to that.

| File | Holds |
|---|---|
| `reports.json` | A run's files, and the report made of them from `<main>` on, to the byte; or why it was refused |
| `runs.json` | Runs, what is done to them step by step, what each step gives or why it is refused, and every file at the end |
| `targets.json` | How to build a project's folder, what is picked in it, and what is then reviewed, flagged and left out |

`conclusions.json`, `commands.json` and `quiet.json` are of later: cases that the program and the plugin's hooks are both held to.

- A file that is no text is held as `{"base64": …}`.
- `"unix": true` marks names that Windows does not allow.
- A refusal must name the same place, field or path. Each program has its own words for it.
- The commit and the root differ each time, so only that there is one, and where the root
  lies, are kept.

The scripts, and the `make.py` that recorded their answers, are in git's history: commit
`dadc74e` is the last that has them.
