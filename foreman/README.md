# foreman, the program

It keeps the record of the work that a coordinating Claude Code session has under way, runs its builds and checks in
turn, keeps the plan of work that takes many waves, and shows it all in a terminal. The [plugin of the same name](../plugins/claude-code/foreman/README.md) carries it for
each system, and tells how it is used.

```
foreman run [--piece <W-12> | --wave <name>] --as <kind> [options] -- <command>
foreman wait <number>  watch a job that runs already, for its result
foreman hand <number> --then <file>   hand over a job that runs already
foreman view           show the work of this project in this terminal
foreman view --looks   print the view's looks, to change them
foreman plan [P-1]     print the plan of this project's work
foreman plan --markdown   the same as a table for a document
foreman plan --export     the same as a file, to make it again from
foreman notes          print what is owed, and the points for pull requests to come
foreman notes --export    all notes as text, which --import <file> takes in
foreman settings       print the settings in force in this project
```

Those are the ones used most: `foreman --help` has all, also for notes, costs, cleaning up, and a project in one file.

[`view.example.toml`](view.example.toml) has every look there is to set.

## Building it

It takes [Rust](https://rustup.rs) 1.90 or later and a C compiler, which SQLite needs. `cargo build --release` makes
`target/release/foreman`. `./check.sh` runs every check; the crate's documentation (`src/lib.rs`) says what is where.

Some tests have a process grow, hang or start others on purpose. Each of them ends itself after 90 seconds and at 1.6 GB at
the most, whatever foreman does.

`./demo.sh` opens the view on a made-up project, in a folder of its own that it deletes at the end. Where a screen changed, make the pictures of
[the tour](../docs/tour/README.md) anew before a release, which takes about a minute: `./demo.sh --pictures ../docs/tour`.
