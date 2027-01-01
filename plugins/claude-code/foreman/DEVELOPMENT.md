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
(cd ../../../plugin-tests && cargo test --test plugins foreman) &   # needs `cargo build` in foreman/
wait
```

The last runs `integration/`: the plugin's own code with the real program, which `claude plugin test` cannot start. See
[`plugin-tests/`](../../../plugin-tests/README.md).

After a change to the program, `./check.sh` in `foreman/`.

| File | |
|---|---|
| `hooks/register.ts` | What happens at each event, and keeping what belongs to one session from the next |
| `hooks/tools.ts` | What Claude reads of the tools |
| `hooks/workers.ts` | The types of agent that compact at a size of their own, and what they are told |
| `hooks/watch.ts` | Signs of life of agents, and the one notice that is held back |
| `hooks/cost.ts` | Whether what a session costs is billed, and what to tell of it |
| `hooks/program.ts`, `paths.ts`, `terminal.ts` | Starting the program, folders on Windows, and how to start the view |

## Things to know

- `foreman plugin` exits 3 where the record is of a newer foreman that does not let this one use it, and for nothing else; any other
  refusal exits 1. `hooks/program.ts` makes a `TooOld` of it, and `ask` in `register.ts` tells the person, once for each load. So that
  code must not come to mean anything else: programs and plugins of two versions meet here.
- A message added in `session.compact` needs `toolUses: []`. Without it Claude Code leaves it out, without a word.
- A plugin's own `session.compact` hook does not hear a compaction that the plugin asked for with `$.session.compact`. That
  call is refused in SDK sessions, as in Zed. `$.command.run` with `compact` works there, and the hook hears that one, with
  the trigger `manual`. Its answer is empty, so only the hook knows whether the session was compacted.
- After a compaction, Claude Code gives the old size until the next answer comes.
- After `/clear`, or a resume within the process, no `session.start` comes. `isAnother` sees it by the session's ID.
- `agent.report` comes when an agent stops, also when it only waits. Its text is the fixed notice or its own words.
- `agent.spawn` comes for a new agent and, with `resume`, each time that one is woken. Where something ended that the agent had
  started in the background, its `prompt` is that notice alone, `<task-notification>…</task-notification>`; after a message it
  is the message. An agent that had handed in may say nothing more after such a notice. It counts as at work all the same, since it
  may edit files; `agent::fallen_silent` takes it for over once it gives no sign, and nobody is told.

- An agent compacts about 33,000 tokens before its `autoCompactWindow`: with 100,000 at about 67k, with 120,000 at about 87k, tried
  with real agents. For the session, `$.session.usage({ breakdown: 'summary' })` gives the threshold itself, and `reserveOf` takes the
  difference from there.
- What Claude Code keeps of a session in the background is in `~/.claude/jobs/<id>/state.json`, which it documents nowhere. `inFlight.tasks`
  counts what the session started and what still runs. `fan` names such things, and may also have some that are over, mostly with a `doneAt`. So
  `own::left` names what runs only where as many without a `doneAt` are left as `inFlight` counts.
- A type of agent that is registered during a turn can be started only from the next one on. So the workers are registered at the
  start, and `agent.offer` hides them until the session coordinates work.
- `$.session.append` with an `agentId` puts a line into a running agent's conversation, behind its next tool result, and the session
  gets no turn by it: tried. An agent takes such a line for foreign and leaves it, unless its task said that it may come, as
  `agent_notes::for_next` does. A refusal is an answer with `deny`, or an error, as for an agent with no running loop.
- An agent's `tokenCount` is the true size of its context: compared with each request in its transcript, it was the same.

## Releasing a version

As for the other plugins; see [adversarial-review's](../adversarial-review/DEVELOPMENT.md#releasing-a-version), with `foreman`
for its name. What is new goes into `foreman/RELEASE.md`.

**The ledger and the reviews go first.** Both are built into foreman, which may only have what their own latest releases have. So
where `ledger-pane/src`, `adversarial-review/src` or `tool-screen/src` changed, release those two, of a change in `tool-screen`
both, and fetch their tags. Then run `foreman/same-as-released.sh`: a tag of foreman's is refused where it fails, and only
after all six builds.
