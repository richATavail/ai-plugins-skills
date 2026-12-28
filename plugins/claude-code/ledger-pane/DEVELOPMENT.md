# Developing this plugin

The plugin runs the `ledger-pane` program, which it holds for each system in
`programs/`. A checkout has none, and git ignores that folder. Build the one for
your computer and put it there, by the name `hooks/program.ts` gives it, for example
on an ARM Mac:

```bash
(cd ../../../ledger-pane && cargo build --release)
mkdir -p programs/macos-arm64
cp ../../../ledger-pane/target/release/ledger-pane programs/macos-arm64/
claude --plugin-dir .
```

That runs this folder's plugin for one session, in place of the one installed. An edit
takes effect at the next start or after `/reload-plugins`; a change to the program has
to be built and copied again. **It uses your own ledger.**

## Releasing a version

1. On a branch, set `version` in `.claude-plugin/plugin.json` and in the program's
   `Cargo.toml`, run `cargo build` there and in `foreman/`, which has this program built in, so that
   both `Cargo.lock` files follow, say what is new in `ledger-pane/RELEASE.md`, under the version, and push.
   Packing fails where the three do not agree. GitHub builds the program for the six systems and tests it there
   (`.github/workflows/ledger-pane.yml`).
2. Run the checks below: GitHub has no Claude Code, so it runs only the
   integration tests of the plugin's.
3. Tag the commit `ledger-pane-<version>` and push the tag. That makes a draft of a
   release with the zip, a download for each system, their checksums and the text. Look
   it over and publish it.
4. Name the zip and its SHA-256, which `SHA256SUMS.txt` has, in
   `.claude-plugin/marketplace.json`, install from that, and only then push `main`, the
   plugin and the new address in one push. Without the zip's address, `main` gives people
   the plugin without its program.

## After every change

From this folder, with the program built, since the integration tests run it
(`cargo build` in `ledger-pane/`, at the top of the repository;
`LEDGER_PANE_PROGRAM` names another build):

```bash
claude plugin validate . &
claude plugin test . &
npx --yes -p typescript@5.6.3 tsc --noEmit -p . &
node --test integration/*.integration.ts &
wait
```

The four are independent, so they run at the same time.

Before a release, run `claude plugin test .` with the oldest Claude Code that `engines` in
`plugin.json` allows too, and with the one that Zed brings, which its Claude agent updates
later than the terminal's. Claude Code leaves a plugin off, without a word in the chat,
where `engines` does not allow it. Loading a folder with `--plugin-dir` does not check it,
so try the limit with an installed plugin.

- `claude plugin test` runs the `hooks/*.test.ts(x)` files. The ledger's
  program, `bd` and `trk`, a made-up tool for the person's tracker commands, are
  stood in for there, so `register.test.tsx` checks which scripts and commands the hooks send
  and when, not what SQLite or a real tracker does with them.
- `integration/*.integration.ts` run `store.ts` through the real program, each
  test in a temporary directory: `migrations` the schema, its migrations and
  twenty writers at once, `backups` the copy made before one, with real files,
  `whereabouts` `git` on real repositories and the search of transcripts, `tiers`
  topics and ledger sessions, `store` items and hostile text, `contract` the
  shared cases.
  `node --test` runs the files side by side and the tests of one file in turn,
  so keep the files about as long as each other; `harness.ts` is what they
  share, and `schemas.ts` holds databases as older versions wrote them. They
  need Node 23.6 or later, which runs TypeScript directly.
  The folder sits outside the plugin's tsconfig, whose types are the hooks
  runtime's.
- `tsc` needs `.claude-plugin/types/`, which Claude Code writes when it loads
  the plugin. Without it, type-check from a `tsconfig.json` kept outside the
  folder that includes the API's `claude-code.d.ts` with `hooks/` and `types/`
  (the recipe is at the top of that file).

## The shared cases

`contract/ledger-pane/`, at the top of the repository, holds the ledger's rules
as JSON cases, which the ledger's other program runs too. To change what is
written, or what a tool takes, change its case there first; a new file is found
by its name, with nothing to add here. The folder's README gives the format.

## Layout

| File | What it holds |
|---|---|
| `hooks/register.tsx` | The hooks, the `/ledger` commands, the `record_decision`, `record_ticket` and `query_ledger` tools, the pane |
| `hooks/store.ts` | Every SQL statement and the schema migration; nothing else speaks to the database |
| `hooks/backups.ts` | The copy of the ledger made before an upgrade: having it made, finding and deleting it |
| `hooks/program.ts` | The program the plugin carries: which build is the machine's, running a job, the home folder |
| `hooks/paths.ts` | How a folder's path is written, on Windows too |
| `hooks/beads.ts` | The `bd` tracker: its commands, its output, refresh, detail and promotion |
| `hooks/commands.ts` | Why a command-line tool gave no answer: too slow, or not run |
| `hooks/tickets.ts` | What `record_ticket` takes, which IDs and links are accepted, and the detail of a ticket whose tracker shows nothing |
| `hooks/trackers.ts` | The person's tracker commands: reading their settings, filling a command in, reading what it prints, which tickets to check |
| `hooks/whereabouts.ts` | Where a session belongs: the repository its root is in, asked of `git`, and the session it carries on, read from its transcript |
| `hooks/capture.ts` | The question dialog's answers, and the topic question's |
| `hooks/tiers.ts` | What each tier lists and folds, the breadcrumb, moving between tiers |
| `hooks/query.ts` | What `query_ledger` takes and answers |
| `hooks/model.ts` | Row labels, session names, detail text, and the texts Claude is given |
| `integration/contract.integration.ts` | The shared cases, run through the plugin's code |
| `integration/*.integration.ts` | The rest, such as `migrations`, `tiers` and `store`: `store.ts` through the real program |
| `integration/harness.ts` | What those three share: a new database for each test, and rows to put in it |
| `types/index.d.ts` | Items, topics, ledger sessions, the `Tracker` interface, and the pane's `$.state` contract |

## Notes

- The `bd` output formats `beads.ts` reads are those of `bd` 1.3.1, unchanged
  from 1.2.2; `beads.test.ts` holds recordings of each. A `bd` upgrade that
  changes them shows up there first.
- Everything that knows `bd` is in `beads.ts`, behind the `Tracker`
  interface. Another tracker needs no code to be recorded or asked about: its
  commands are the person's settings, so none of its tools is named here except
  in the README's examples and in test data. Only capturing its tickets from the
  shell would take another module implementing `Tracker`.
- Every capture hook runs the tool first and records afterwards, and catches
  its own failures: a broken ledger must never block or alter a tool call.
- Schema changes bump `SCHEMA_VERSION` in `store.ts` and add a migration step
  beside the others there. Raise `oldest_reader` (`OLDEST_READER`, and the row
  in `compatibility`) in the same step only when an older version would misread
  the database or could not write to it; a change that only adds something
  leaves it alone, and older versions go on opening the file.
  `migrations.integration.ts` migrates a recorded database of each older schema.
