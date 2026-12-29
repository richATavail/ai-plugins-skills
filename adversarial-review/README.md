# adversarial-review, the program

The program behind the [Claude Code plugin](../plugins/claude-code/adversarial-review) of
this name, in which an independent agent reviews a change, or existing code. The program
keeps the reviews: it measures what is to be read, records what the reviewers find and
what became of it, and writes the report. It also shows a project's reviews in a terminal.

**It does no review by itself.** That is Claude's part, by the plugin's skill. The program
calls no model and sends nothing anywhere.

**With the plugin you need nothing from here:** it carries a build of this program for
macOS, Windows and Linux.

## Get it

- **With the plugin** you have it already: run `/review-terminal` in Claude Code. It puts
  the program at `~/.claude/adversarial-review/bin/`, keeps it up to date, and says how to
  start it.
- **Without the plugin**, to read reviews that were made elsewhere, download the one for
  your computer from the
  [newest of its releases](https://github.com/richATavail/ai-plugins-skills/releases?q=adversarial-review)
  from 0.9.0 on, which says how, for each system. It is a single program, with nothing else
  to install.
- **Or build it** from this folder. It takes [Rust](https://rustup.rs) 1.90 or later.
  `cargo build --release` makes `target/release/adversarial-review`.

## See reviews in a terminal

```sh
adversarial-review view
```

Run it in any folder of a project. It lists the project's reviews; Enter opens one, and
`?` lists the keys. You read each finding beside its code, decide on it, and hand a new
review to a Claude chat that is open. The plugin's README tells
[the whole of it](../plugins/claude-code/adversarial-review/README.md#in-a-terminal).

To change its colors and layout, copy [`view.example.toml`](view.example.toml) to
`~/.claude/adversarial-review/view.toml`. `adversarial-review view --looks` prints the
looks in force, and `adversarial-review settings` everything else that is set here, and by which file.
With foreman you [pick them from a list](../plugins/claude-code/foreman/README.md#colors) instead.

## For other programs

`adversarial-review read --project <folder>` prints a project's reviews as JSON, with those of
its other worktrees, and changes nothing.

## Where reviews are kept

In the project, in `.adversarial-review/`, with a folder for each review.
[What is in it](../plugins/claude-code/adversarial-review/README.md#where-reviews-are-kept)
is told in the plugin's README.

## What the plugin asks of it

`adversarial-review tool <name>` and `adversarial-review plugin <name>` each take one JSON
object on standard input and answer with one. The first are Claude's tools, the second
what the plugin's own code needs. They are made for the plugin of the same version, and
change with it: do not build on them.

## Working on it

```sh
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps
```

- What the Python scripts before it answered is kept as
  [cases](../contract/adversarial-review), and the tests hold the program to them.
  `conclusions.json` has how several reviewers' conclusions become one, by which the
  plugin's pane goes too.
  `commands.json` beside them has the commands that the plugin's pane and this view must
  write alike, and the plugin's tests run it too.
- The tests that show the view in a terminal run on macOS and Linux only. On Windows it
  is tried by hand.
- `RELEASE.md` is the text of the next release, and `downloads.sh` packs its downloads.
  The plugin's [`DEVELOPMENT.md`](../plugins/claude-code/adversarial-review/DEVELOPMENT.md)
  tells how one is made.
- What was found out about Windows, and why things are done as they are there, is in
  [`docs/windows-support.md`](../docs/windows-support.md).
