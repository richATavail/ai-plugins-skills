# The ledger's rules, as cases

The Claude Code plugin (`plugins/claude-code/ledger-pane`) and the ledger's own
program write to one database, so they must follow the same rules. These cases
say what the rules are, and the tests of both run them all. To change a rule,
change its case first.

## `written/`: what an action writes

One JSON file for each case, named for the rule. The project is `/work/project`,
and the steps are done one after another on a new database.

| Part | Holds |
|---|---|
| `why` | The rule, in a sentence |
| `start` | What is there first: `sessions` with who raises items in each, then `items` and `events`. `session_id` is who raised an item, or whom an event is told to; `is_settled`, `is_reported` and `is_checked` stand for whether that time is set |
| `steps` | What is done, and what each `gives` |
| `end` | Every item, by tracker and ID, and every event, in order |

| `do` | Does | `gives` |
|---|---|---|
| `open` | Records a decision; `as` names the ID it gets | `opened` |
| `edit` | Changes an open decision's `title`, `options`, or both; null leaves one alone | `edited`, `unchanged`, `settled`, `missing` |
| `settle` | Resolves or drops an open decision | `settled`, `missing`, or `already` and how |
| `track` | Records a ticket | `tracked`, `already` |
| `update` | Changes a tracked ticket by the fields given | `updated`, `missing` |
| `answers` | Reads the person's answers waiting for the chat | Each decision's ID, and the answer |
| `take` | Takes the person's changes the chat has not been told | Each one, oldest first |

`by` is the ledger session whose chat acts, `S-0001` when left out. A name such as
`$d` stands for an ID a step made. No time is compared, only whether one is set.
`options` is compared as the text stored: compact JSON.

## `accepted/`: what a tool takes

One file for each tool: an `input` as an agent sent it, with what it `reads` as,
or that it is `refused`. The words of a refusal are each program's own.
