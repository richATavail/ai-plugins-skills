# Developing this plugin

The plugin holds no rules of its own. It passes on what Claude calls its tools with, and what Claude Code tells of the session
and its agents, to the `foreman` program, which it holds for each system in `programs/`. A checkout has none, and git ignores
that folder. Build the one for your computer and put it there, by the name `hooks/program.ts` gives it:

```bash
(cd ../../../foreman && cargo build --release)
mkdir -p programs/macos-arm64
cp ../../../foreman/target/release/foreman programs/macos-arm64/
claude --plugin-dir .
```

To try it without touching your own record, put a script in the program's place that sets `HOME` to another folder and then
starts the program.

The design is in `docs/superpowers/specs/2026-12-26-orchestration-plugin-design.md`, and that of the view in
`2026-12-27-foreman-view-design.md`, both at the top of the repository.

## After every change

From this folder, side by side, since they do not depend on each other:

```bash
claude plugin validate . &
claude plugin test . &
npx --yes -p typescript@5.6.3 tsc --noEmit -p . &
node --test integration/*.integration.ts &   # needs `cargo build` in foreman/
wait
```

After a change to the program, `./check.sh` in `foreman/`.

| File | |
|---|---|
| `hooks/register.ts` | What happens at each event, and keeping what belongs to one session from the next |
| `hooks/tools.ts` | What Claude reads of the tools |
| `hooks/watch.ts` | Signs of life of agents, and the one notice that is held back |
| `hooks/program.ts`, `paths.ts`, `terminal.ts` | Starting the program, folders on Windows, and how to start the view |

## Things to know

- A message added in `session.compact` needs `toolUses: []`. Without it Claude Code leaves it out, without a word.
- A plugin's own `session.compact` hook does not hear a compaction that the plugin asked for.
- After a compaction, Claude Code gives the old size until the next answer comes.
- After `/clear`, or a resume within the process, no `session.start` comes. `isAnother` sees it by the session's ID.
- `agent.report` comes when an agent stops, also when it only waits. Its text is the fixed notice or its own words.

## Releasing a version

As for the other plugins; see [adversarial-review's](../adversarial-review/DEVELOPMENT.md#releasing-a-version), with `foreman`
for its name. What is new goes into `foreman/RELEASE.md`. The ledger and the reviews need their `read` commands
released first, or foreman shows neither.
