# adversarial-review-resolve

Works through the findings of an [`/adversarial-review`](../adversarial-review/README.md)
run. It records decisions and does not edit source: a finding is marked `fixed`
only after you, or a session of yours, have fixed it.

## Use

```
/adversarial-review-resolve [<run dir> | <report.html> | <findings.jsonl> | <run id>] | --list | --list-pending | --list-resolved | --list-closed
```

- **`--list`, `--list-pending`, `--list-resolved`, `--list-closed`** show the
  runs in the repository. A run is pending while its reviewer is running or any
  finding is open, resolved when none is open but it is not yet closed, and
  closed once it has been closed (it may still hold deferred findings that say
  where they went).
- **With a run** (or the only pending one, when there is exactly one) it
  re-reads the code for each open finding, since a finding was true of the tree
  the review saw and its anchor may have moved. It shows each finding's verdict
  (still present, gone, or cannot tell) in one table, and leaves the decision to
  you. You then record each as fixed, invalid or deferred.
- With a decision it can record the command that showed it and what that printed,
  and your own severity where you differ from the reviewer. Both severities are kept.
- When nothing is open, it closes the run. A deferred finding must say where
  it went (a tracker id or a written reason) before the run will close.
- A closed run can then be deleted, on your yes. It never deletes a run on its
  own, and never one that is not closed.

It reads `run.json` and `findings.jsonl`, never the HTML, and it changes them
only through the plugin's own tools.

It ships with the review skill in the `adversarial-review` plugin: see the
[plugin's README](../../README.md) to install it.
