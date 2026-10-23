# Developing this plugin

The plugin is read in place from this folder (see `../README.md`), so an edit
takes effect at the next session start or after `/reload-plugins`.

## After every change

From this folder:

```bash
claude plugin validate .
claude plugin test .
npx --yes -p typescript@5.6.3 tsc --noEmit -p .
node --test integration/store.integration.ts
```

- `claude plugin test` runs the `hooks/*.test.ts(x)` files. `sqlite3` and `bd`
  are stood in for there, so `register.test.tsx` checks which scripts the hooks
  send and when, not what SQLite does with them.
- `integration/store.integration.ts` runs `store.ts` against a real `sqlite3`
  in a temporary directory: the schema, hostile text, and twenty writers at
  once. It needs Node 23.6 or later, which runs TypeScript directly. Its folder
  sits outside the plugin's tsconfig, whose types are the hooks runtime's.
- `tsc` needs `.claude-plugin/types/`, which Claude Code writes when it loads
  the plugin.

## Layout

| File | What it holds |
|---|---|
| `hooks/register.tsx` | The hooks, the `/ledger` command, the `record_decision` tool, the pane |
| `hooks/store.ts` | Every SQL statement; nothing else speaks to the database |
| `hooks/capture.ts` | Reading `bd` commands and output, and the question dialog's answers |
| `hooks/model.ts` | Grouping, row labels, and the texts Claude is given |
| `types/index.d.ts` | The items and the pane's `$.state` contract |

## Notes

- The `bd` output formats `capture.ts` reads are those of `bd` 1.2.2;
  `capture.test.ts` holds recordings of each. A `bd` upgrade that changes them
  shows up there first.
- Every capture hook runs the tool first and records afterwards, and catches
  its own failures: a broken ledger must never block or alter a tool call.
- Schema changes bump `SCHEMA_VERSION` in `store.ts` and add a migration in
  `open`; a database newer than the plugin is refused, not read.
