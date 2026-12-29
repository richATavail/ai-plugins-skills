# plugin-tests

Runs the plugins' own code against the programs they start.

`claude plugin test` runs a plugin's hooks, but lets a test neither start a program nor open a file. So it cannot say whether a
plugin and its program understand each other, or whether the ledger plugin's SQL does what it should on a real database. This
program can: it has a small JavaScript engine built in ([QuickJS](https://github.com/quickjs-ng/quickjs)), takes the types
out of the TypeScript ([oxc](https://oxc.rs)), and runs it. Nothing has to be installed but Rust. It is for developing the
plugins and a part of none.

```bash
./check.sh                                  # everything: builds the three programs, then runs all tests
cargo test --test plugins ledger            # one plugin's: ledger, reviews or foreman
cargo test --test plugins ledger_store -- --show-output   # one file's, with the name of each test
```

A test uses `target/debug/` of each program, so build that first, or name another build with `LEDGER_PANE_PROGRAM`,
`REVIEW_PROGRAM` or `FOREMAN_PROGRAM`, as a whole path.

| | |
|---|---|
| `plugins/claude-code/*/integration/*.integration.ts` | The tests. A new file needs a line in `tests/plugins.rs`; a test there fails without it |
| `tests/shared.rs` | One ledger, used by its program and its plugin at once |
| `tests/harness.rs`, `failing.ts` | That what is wrong fails, so that the others can be believed |
| `src/testing.js` | What a test may import from `testing`: comparing, files, starting programs |
| `src/outside.rs` | The same from Rust's side |
| `src/modules.rs` | Finding what a file imports, and taking the types out |

The engine has no timers, no network, and of addresses and sorting by language only what the plugins use.
