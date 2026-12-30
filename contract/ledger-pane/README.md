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
| `start` | What is there first: `topics`, `sessions` with who raises items in each and its `topic`, then `items` and `events`. `session_id` is who raised an item, or whom an event is told to; `is_settled`, `is_reported` and `is_checked` stand for whether that time is set, `is_reported_anew` for whether a report came since the start, and `is_updated` and
`is_created_anew` for whether those times are others than at the start |
| `steps` | What is done, and what each `gives` |
| `end` | Every item, by tracker and ID, and every event, in order; `held`, where it is given, every held answer in the order given, with `stands` for whether it would still be sent, and `is_on` for whether answers are held; where `sessions` is given, every ledger session too, in the order they were made, with `is_asked` for whether it was asked about a topic; where `questions` is given, every question as both programs read it, in the order they were put down, with what was `said`: who, the words, and whether they ask back |

| `do` | Does | `gives` |
|---|---|---|
| `open` | Records a decision; `as` names the ID it gets | `opened` |
| `edit` | Changes an open decision's `title`, `options`, or both; null leaves one alone | `edited`, `unchanged`, `settled`, `missing` |
| `settle` | Resolves or drops an open decision | `settled`, `missing`, or `already` and how |
| `track` | Records a ticket | `tracked`, `already` |
| `update` | Changes a tracked ticket by the fields given | `updated`, `missing` |
| `answer` | Answers an open decision with an option or a reply (`kind`); `is_read` says that the person has read its last wording | `saved`, `held`, `refused` |
| `batch` | Has answers held from now on | `on` |
| `leave` | Sends every answer that is held, and holds no more | `sent`, and how many |
| `take_back` | Takes back the held answers to the decisions `ids` | `taken`, and how many |
| `reopen` | Makes a settled decision open again | `reopened`, `missing` |
| `mark` | Marks a ticket done or open, by `is_open` | `updated`, `missing` |
| `untrack` | Stops tracking a ticket | `untracked`, `missing` |
| `move` | Moves an item `to` another `session`, or to a new one with this `name` in a `topic`, null for none; `as` names the ID that one gets | `moved`, `missing` |
| `answers` | Reads the person's answers waiting for the chat | Each decision's ID, and the answer |
| `take` | Takes the person's changes the chat has not been told | Each one, oldest first |
| `ask` | Puts down a question of the person's in a `topic`, null for none; `as` names the ID it gets | `asked` |
| `write` | Has the person write more on a question | `written`, `missing` |
| `respond` | Has the chat answer a question, or ask back with `is_asking` | `taken`, `more` and what the person wrote meanwhile, `closed`, `missing` |
| `tell` | Tells the chat of the questions `ids`, as they are now or, with `is_read_before`, as `read_questions` found them | `told`, and of how many |
| `read_questions` | Reads the questions, for a later `tell` | `read` |
| `close`, `urgent`, `bead`, `see` | Closes a question, marks it by `is_urgent`, notes its `bead`, or notes that the person opened it and saw the first `read` of its words, all where that is not given | `changed`, `same` |

`by` is the ledger session whose chat acts, `S-0001` when left out. A step with
`person` is done by the person, and `by` is then the one whose chat raised the item.
An answer to Claude's own waits for the plugin to send it. When a Claude chat's set
is complete (DESIGN.md §5.7) only the plugin can tell, so that is no case here. A name such as
`$d` stands for an ID a step made. No time is compared, only whether one is set.
`options` is compared as the text stored: compact JSON.

## `names/`: what a ledger session is called

`sessions.json` has the name of a session made for an item's `title`, with `DAY` for the
day it is made. Its length counts as JavaScript's does.

## `links/`: what is a link

`links.json` has texts, what is `shown` of each in a row, where a link has its words
alone, and its `goals`: every target once, `web` for an address and `file` for a name.
The names of files that stand in a text by themselves are the program's own matter.

## `accepted/`: what a tool takes

One file for each tool: an `input` as an agent sent it, with what it `reads` as,
or that it is `refused`. The words of a refusal are each program's own.

## `paths/`: how a path is written

`windows.json` has paths of Windows' as a program may be `given` them, and each as it is
`written` in the ledger: as git writes it, so that one folder is one project.

## `trackers/`: which commands of the person's are run

| File | Holds |
|---|---|
| `settings.json` | What `trackers.json` may say: the `settings`, and the `content` command `kept` of each tracker whose entry holds up |
| `commands.json` | Filling a command in for one ticket: `run`, the ticket's `id` and `url`, and the tracker's `links`, with the arguments it `gives` or that it is `refused` |

A ticket's ID and link may be anyone's, so what these refuse is what keeps them from
running code, or from sending the person's login elsewhere.
