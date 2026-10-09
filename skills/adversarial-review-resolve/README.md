# adversarial-review-resolve

Works through the findings of an [`/adversarial-review`](../adversarial-review/README.md)
run. It records decisions and does not edit source: a finding is marked `fixed`
only after you, or a session of yours, have fixed it.

## Use

```
/adversarial-review-resolve [<run dir> | <report.html> | <findings.jsonl> | <run id>] | --list | --list-pending | --list-resolved
```

- **`--list`, `--list-pending`, `--list-resolved`** show the runs in the
  repository. A run is pending while its reviewer is running or any finding is
  open, and resolved otherwise (it may still hold deferred findings).
- **With a run** (or the only pending one, when there is exactly one) it
  re-reads the code for each open finding, since a finding was true of the tree
  the review saw and its anchor may have moved. It shows each finding's verdict
  (still present, gone, or cannot tell) in one table, and leaves the decision to
  you. You then record each as fixed, invalid or deferred.
- When nothing is open, the run can be deleted. It never deletes a run on its own.

It reads `run.json` and `findings.jsonl`, never the HTML, and it changes them
only through `scripts/runs.py` in the review skill's folder.

Install it with the review skill: see [`../README.md`](../README.md).
