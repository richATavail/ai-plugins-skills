# Foreman in Zed, and beside a second coordinating session

Of 2026-12-29. It holds what a trial found, the decisions that were made on it, and the work that follows from them.
The order of that work is approved (D-P37V): it stands in the project's plan P-2, rows P-2.53 to P-2.58.

## Why

Claude can run inside the Zed editor, which starts it over ACP (the Agent Client Protocol) and shows the
chat itself. The trial was to find out what of foreman works there. While it ran, a second session
coordinated foreman's own development in the same project, in a terminal. That raised a second question:
how foreman behaves with two coordinating sessions at once.

**No code was written for this.** The trial's session only tried things out and read the code.

## What it ran on

| | |
|---|---|
| Host | Zed, `claude-agent-acp` 0.120.1, Agent SDK 0.3.355 |
| Claude Code | 2.1.355 in Zed; 2.1.358 in the terminal session |
| Plugins | foreman 0.7.0, ledger-pane 3.9.0, adversarial-review 0.24.0 |
| Code that was read | commit `b8e5ac7`, foreman 0.8.0 before its release, so newer than the plugin that ran |

Such a session has no terminal of its own (`CLAUDE_CODE_ENTRYPOINT=sdk-ts`).

## Part 1: Zed

### What works

| What | How it was seen |
|---|---|
| `/foreman`, the state page, pieces | Used throughout |
| foreman waking the session by itself | The limit warning, a job's result and a failed compaction all arrived |
| Agents tied to their pieces | Piece, note, report and context size were all there (W-08) |
| An agent that finishes wakes an idle session | Its report began a new turn with nothing typed, on the second try; in the first the session was busy already |
| `foreman run`, and handing a job over with `--then` | Jobs 363 to 365 passed; the notes came back whole (W-09) |
| The ledger: topic, decisions, questions in a dialog | Topic "zed-review"; D-78DM was opened from Zed |
| `foreman view` in Zed's terminal panel | The board drew whole, with colors and frames, and showed the running agent on W-08. The screens of a piece, the sessions and the plan drew whole too, and the tabs changed with `]` and by mouse |
| The ledger's own view in Zed's terminal panel | Drew well and its keys worked, by the person's word |
| What `/foreman on` answers | Shown in Zed's chat |
| An answer given in the ledger | During a turn it was on the state page (D-78DM); after a turn it came as a prompt and began a new one (D-2Y4Y) |
| `/compact`, typed by the person | It compacted, kept what it was told to keep, and foreman's new state page followed by itself |

### What does not

**foreman's compact tool cannot compact its own session.** Claude Code does not offer
`$.session.compact` to plugins in SDK sessions yet, and says so:

> not available in a headless (-p / SDK) session yet: compaction here runs inside a turn (a /compact prompt)

foreman first answers that the session will be compacted once its turn is over. The failure is reported only after
that. The context stays as it was.

### A way around it

Tried on 2026-12-29 with a throwaway plugin, in three separate sessions of the Claude Code 2.1.355 that Zed runs
(`-p`, stream-json, Haiku). Each call was made 300 ms after a turn ended, as foreman makes its own.

| Call | Outcome |
|---|---|
| `$.session.compact({ instructions })` | Refused, with the error above |
| `$.prompt.submit({ text: '/compact …' })` | Refused: a text that begins with `/` has to go through `$.command.run` |
| `$.command.run({ command: 'compact', args })` | **Compacted**, from 22,957 to 4,873 tokens. The text to keep arrived, and a prompt that the plugin submitted next was answered from the summary |

What differs from the direct call, for whoever builds it:

- **foreman's own `session.compact` hook hears this one,** with the trigger `manual`. That hook adds the state page
  already, so `compactNow` must not add it a second time. It does not hear a direct call.
- **`$.command.run` resolved to an empty object,** so its answer does not say whether the session was compacted. The hook does.
- It is refused inside a hook that the turn waits on. foreman calls it from a timer after the turn, which worked.

Not tried: the same inside Zed, from foreman itself, on a long context, or where a hook refuses the compaction.

**What foreman and the ledger tell the session by themselves is not seen in Zed's chat.** The limit warning (94%) is in the session's
transcript as a prompt of the plugin, but Zed's chat goes from the answer to `/foreman on` straight to Claude's first
tool call. The person sees Claude begin by itself and learns why only if Claude says it. The
same was so for a thread that the ledger delivered (Q-A34D): the person saw it in foreman's view only, and in the chat just
the reply. Whether the adapter or Zed leaves these prompts out was not looked into.

Agents at work, and foreman's or the ledger's panes, notices and status line, are not seen in the chat either, by the person's word.
In Zed the views in the terminal panel are where the person sees them.

### The limit stayed at 94%, while Claude Desktop said 95%

The person doubted that foreman keeps the usage up to date: it said 94% for the whole trial, and Claude Desktop's account page says 95%.

- foreman shows what Claude Code tells it. New sessions outside foreman got 94% (0.94) from Claude's servers too, at 13:51, 14:59 and
  15:00:43. So foreman does not hold back a newer number.
- Desktop is one point higher in both numbers that can be compared: 95% to 94% for the week, and 51% to 50% for the limit of the
  Fable model. (The servers' answer names that second limit by a code only; that it is Fable's is inferred, as it resets at the same time.) The
  same small gap in both speaks for rounding down on one side and up on the other. A newer source for Desktop is not ruled out. Either way foreman can be a point behind what the person sees, and its warnings with it.
- Fable has a limit of its own, up to half of the week's. foreman does not show it: Claude Code gives plugins only the limit of the week.
- foreman does not say when it last heard the number. The person read "week 94%, resets Dec 31, 13:00" on the board as last updated at
  13:00; the time is that of the reset.

### Jobs in detail

Tried from the session in Zed on 2026-12-29 with `sleep` and `sh`, jobs 366 to 375 of W-09, nearly all as measurements.

| What | Outcome |
|---|---|
| Waits in line | "waits for 9 cores, 2 free"; began by itself once they were free |
| A command fails | Its exit code came through (3) |
| A command itself ends with 75 | Given as 1, so not mistaken for "still runs" |
| Time limit | Stopped after 1 min, exit 124 |
| `foreman stop` | Stopped, and said by whom; exit 143 |
| Longer than 4 min | Exit 75 after 240 s, with what to do next; the job went on |
| `foreman wait` | Watched the same job from a second place and gave its result, exit 0 |
| `foreman hand --then` on a running job | The run that watched let go with 75; the result and the notes woke the idle session |
| `foreman hand --if-failed`, `run --if-failed` | The notes came for a quick check that failed (exit 4) |

Points for the wording, none of them due to Zed:

- **`--if-failed` does not bring its notes for a measurement that ends with an error,** since that "has no wrong end" (`wants_a_look` in
  `foreman/src/handover.rs`). `foreman hand` still answered "with your notes only if it fails", and the notes of job 373
  (exit 4) were left out without a word. They do come where a measurement was stopped or cut off, reached its time limit, had files changed
  while it ran, or ran on code that is not confirmed.
- After exactly 4 minutes the message said "has run for 3 min".

W-09 has a failed quick check since then, which was made to fail for this.

### Not tried yet

- Compaction that comes by itself when the context is full.

## Part 2: two coordinating sessions in one project

### What foreman does today

Read in the code and the design, and seen where it says so.

| What | With two sessions | Seen in the trial |
|---|---|---|
| Pieces | Each belongs to the session that started it, which alone is woken for its agents | Yes: the page said "1 open piece of other sessions" |
| Branches | Two open pieces cannot be on one branch | No |
| Plans | One open plan for each session | Yes: this session had none, while the project had P-2 |
| Jobs | One line for the whole computer | No: no two jobs met |
| Taking work over | Only the person can do it, with `/foreman take` or in the view | No |
| An answer to a decision | Goes to the session that asked | Yes: D-78DM and D-2Y4Y came to this session |
| A thread that the person starts | Goes by topic; if several sessions are in it, to the one whose agents work for it, else to the one used last | By topic, yes: Q-A34D was started in the topic "zed-review", which only the session in Zed has, and came to that session while it was idle. Two sessions in one topic, were not tried. The trials with no topic (Q-AHZ1) and with the other session's (Q-XQQ5) were spoiled, see 8 |
| The view | Shows all sessions together | Yes: W-07, W-08 and W-09 on one board |

### What needs care

1. **Findings of the other session's review showed on this one's pieces.** W-08 and W-09 were new and empty, and
   each said "11 open findings". foreman gives a review to every piece with identical code
   (`reviews_of` in `foreman/src/state.rs`), and the other session had just had that commit reviewed. It is not
   caused by Zed: the review is of the tree `84b940e`, and both pieces have that tree. A new file that git does not
   track yet changes nothing, as the tree has only tracked files; W-08 kept its findings with one. A session could set out to mend findings that the other is mending already.
2. **The main checkout is shared.** The other session changed a file there during the trial. Nothing was found that keeps two sessions from both editing or
   committing there. Pieces in worktrees of their own avoid it, which is a practice and not a rule that foreman enforces.
3. **The state page says little of the other session:** how many pieces it has, not which. That is
   on purpose, so that a session does not take them for its own, but it cannot tell that both are at the same task.
4. **A session without a plan is not told that the project has one.** The plan tool's `show` answered "this session has
   no plan: begin one with action create", while P-2 stood at 39 of 49 rows done. A second session could begin a
   competing plan for the same work.
5. **`foreman plan` in the terminal does not say whose plan it prints.** Called from this session it printed P-2, which
   is not this session's. That it is the other session's was inferred from its rows, which are on W-07.
6. **The board does not say which session anything belongs to.** Seen in the view of 0.7.0, with both sessions there:
   - "Now" had three lines without a name: "working, 19 min", "Adversarial review · handed in, something of its still
     runs" and "waits for: 1 agent". They read as one session that does all three. The first two were the terminal
     session's, the third was that of the session in Zed. By the code each session has its own line, but no label
     (`now_on` in `foreman/src/view/screens.rs`).
   - The bottom line gives the context of one session only, the first that is found with work, but counts the agents of all:
     "orchestrator 206k of 800k · 1 agent" put the agent of the session in Zed beside the size of the other
     (`orchestrator` in the same file). How full the second session is stands nowhere on the board.
     0.8.0 adds a third state there, for a session that is silent but still runs; it counts the agents of all as before.
   - The cards of the pieces name no session.
   - All three pieces said "11 open findings", though one review of W-07 found them (see 1).
7. **The other screens.**
   - The sessions (`s`) are told apart by the time they began and an ID, `88b47db0` and `c39ebcff`, not by name,
     topic or where they run. This is the one screen that gives each session's context size.
   - The screen of a piece does not say whose it is, nor does the plan's.
   - W-08 showed the review of W-07 as its own: "11 found, 11 fixed", with its cost of $5.17.
   - A session of Dec 28 stood under "Gone, with open work" with "0 open pieces". By the code
     (`orchestrates` in `foreman/src/session.rs`) more than open pieces counts as open work, also that coordinating
     is still switched on. The screen does not say which it was here.
8. **Looking a thread up counts as having been given it, in any session.** The session in Zed looked up Q-AHZ1 and Q-XQQ5
   by their IDs and left them unanswered on purpose. The ledger noted both as given to it. Q-AHZ1 was then handed to nobody,
   though that session was idle for six minutes. The person had to ask in this chat, and the terminal session answered both at last.
   The terminal session has noted this fault to be mended.
   Beside it, `query_ledger` said "It waits for you: answer it" of Q-XQQ5 too, which was put in the other session's topic.

By the design of the ledger (`plugins/claude-code/ledger-pane/DESIGN.md`) a thread in no topic goes to any open session of the
project: first to one that has no topic either, then to one that has had agents work for it, then to the one used last. Where
both have topics and have had agents, as here, the last one used gets it, which the person can hardly foresee. A thread that is not
urgent is handed over once its session has been idle for two minutes; a message typed in the chat begins that wait anew.

**A thread in the terminal session's own topic was not seen to arrive.** Q-XQQ5 was put there at about 14:27. That session worked
until 14:32, was idle for one minute, worked again until about 14:34, and was asked by the person at 14:36 why it had not
answered; it had to look the thread up. By the code (`dueFor` in `hooks/telling.ts`) the lookup from Zed did not hold this one
up, as it held up Q-AHZ1, and it would have come once two whole minutes were idle. That is read, not seen. For the
person it was nine minutes without a word on why nothing came.

Three threads were seen to be delivered by themselves to the session in Zed: Q-A34D and Q-HFK9, which were not urgent, and the
urgent Q-D31Z. By the person's word an urgent one reached the terminal session too.

**A thread in no topic went to the session used last,** as designed: the urgent Q-7AZ1 came to the session in Zed at 14:56:27. That
session's last turn had begun at 14:51:29, the terminal session's at 14:39:31. In which topic Q-D31Z was started is still to be noted. The message that brings a thread does not say its topic.

**Urgent threads reached both sessions; threads that are not urgent mostly did not come.** The person put urgent ones to both, and
each was delivered. Of those that are not urgent only Q-A34D came at first, and Q-HFK9 once the chat was left alone. The transcripts give the times (idle from the last answer to the next message):

| Session | Idle | What ended it |
|---|---|---|
| Zed | 14:16:52 to 14:25:42, almost 9 min | Q-A34D was delivered |
| Zed | 14:30:35 to 14:36:57, over 6 min | The person; Q-AHZ1 was held up by the lookup |
| Zed | 14:38:32 to 14:40:10, 1 min 38 s | The urgent Q-D31Z |
| Zed | 14:40:21 to 14:42:10, 1 min 49 s | The person, who missed a thread that was not urgent |
| Zed | 14:42:41 to 14:44:43, 2 min 2 s | Q-HFK9, not urgent, was delivered: nobody typed meanwhile |
| Terminal | 14:32:37 to 14:33:35, 1 min | The answer to a decision |
| Terminal | 14:34:10 to 14:36:16, 2 min 6 s | The person, who asked after Q-XQQ5 |
| Terminal | 14:37:24 to 14:39:31, 2 min 7 s | An urgent thread |

For the session in Zed the pause of two minutes explains it, and leaving the chat alone showed it: every message begins the wait anew, so in a chat that is in use such a
thread hardly ever comes. 

**In the terminal session something else holds them back.** A thread that is not urgent waited there for more than eight minutes, by
the person's word, while the session had been still since 14:39:36. Its sign was fresh and named the right topic. The cause:

- The ledger gives such threads only while no agent of the session is `running`, `waiting` or `pending` (`hasAgentAtWork` in
  `hooks/register.tsx`). By Claude Code's API an agent is also `waiting` on background work that it owns.
- A review agent of that session handed in at 13:26, but a command of its still ran at 14:58: it had hung for an hour and
  44 minutes. foreman's board said so: "Adversarial review · handed in, something of its still runs".
- An urgent thread does not ask for this, and came.

**Confirmed by trying it.** With the person's yes the hung command was ended at 15:02:57. At 15:03:00 Claude Code reported the agent as
completed, which woke the session. That turn ended at 15:03:01, and at 15:05:03 the thread (Q-JPNW) was delivered by itself.

So one hung command of an agent that is long done holds back every such thread, without a word to the person.

**To try again,** with urgent threads (they begin with `!` and are handed over within seconds, also during a turn), and with no
session looking them up before they are answered:

| Thread | Put in | Expected |
|---|---|---|
| `! Terminal topic: who got this?` | "orchestration-plugin" | The terminal session answers |
| `! No topic: who got this?` | No topic | The session that was used last answers. **Done with Q-7AZ1: it did** |

The same without `!` was done too: Q-HFK9 came to the session in Zed, Q-JPNW to the terminal session.

### Already planned elsewhere

The other session has these, and they are not repeated here:

- Choosing in the view which session or topic to look at: bead `ps-2ps3`.
- Whom a thread goes to when two sessions coordinate: decision D-TDF1.

## Decisions

| ID | Question | Recommended | Decided |
|---|---|---|---|
| D-78DM | What should the compact tool do where a session cannot compact itself? | Refuse at once, and have the agent ask the person to type `/compact` with the text to keep | 2026-12-29: as recommended; replaced by D-B35A the same day |
| D-B35A | Replaces D-78DM: how should the compact tool work in Zed? | `$.command.run` where the direct call is refused; only if that fails too, have the agent ask the person | 2026-12-29: as recommended |
| D-2Y4Y | Should a new piece with no changes of its own show the findings of another's review of the same code? | No, only once it has commits or changes of its own | 2026-12-29: as recommended |
| D-TDF1 | With two coordinating sessions, whom does a thread go to? | The one the person is looking at | 2026-12-29: the session picked in the view; with all shown it goes by topic, as now. Asked by the other session |
| D-7H0P | When should a thread that is not urgent reach its session? | With the next message the session gets, or after two idle minutes, whether or not agents work | 2026-12-29: as recommended. Asked by the other session |
| D-P37V | Take the findings into plan P-2 in the proposed order? | Faults first, then the names of sessions on the board with the choice of a session, then the wording; the rest stays noted | 2026-12-29: as recommended. Asked by the other session |

## Planned work

These are in the project's plan P-2. What is called an investigation here is only noted, and not planned.

| What | Status | What it needs in code |
|---|---|---|
| Compact tool in SDK sessions | Planned (D-B35A) | `compactNow` in `hooks/register.ts`: `$.command.run` where the direct call is refused, the state page only once, then a short prompt to go on without that page, or the session stays idle after it, and the request to the person if both fail. Tests for each. The note in `DEVELOPMENT.md` that the plugin's own hook does not hear a compaction it asked for holds only for the direct call. Then a trial in Zed itself, on a long context |
| Findings on pieces without changes | Planned (D-2Y4Y) | `reviews_of` in `foreman/src/state.rs`. A new file that git does not track should not count as a change: the findings stayed on W-08 with one. To check when it is built: by "commits of its own" a piece that is stacked on another's branch may still get that one's findings. The other way is that a review whose branch belongs to another open piece does not count for this one by its tree alone |
| Plan tool: where a session has no plan, name the project's open ones and say that another session keeps them | Proposed | The answer of `show`, and perhaps of `create`, in foreman's program |
| `foreman plan`: say which session keeps the plan | Proposed | The heading that the command prints |
| The board: name the session on each line of "Now" and on each piece, once there is more than one | Proposed, to be joined with `ps-2ps3` | `now_on` and the cards in `foreman/src/view/screens.rs` |
| Sessions by the name that Claude Code gives them, with topic and pieces; a piece and a plan say whose they are | Proposed, to be joined with `ps-2ps3`, which has the names | The screens of the sessions, a piece and the plan in `foreman/src/view/screens.rs` |
| "Gone, with open work": say what is open where it is no piece | Proposed | The list of sessions in the same file |
| Zed: have the person see why Claude began by itself | Investigation | Of foreman and the ledger alike. Perhaps their messages ask Claude to say first what woke it; first find out what leaves them out |
| `query_ledger`: say whom a thread waits for, and "for you" only where that is so | Proposed | The ledger's answer to the tool |
| A thread that was looked up, but not answered, is still handed over | Noted by the terminal session | Where `query_ledger` notes that a question was read, in the ledger's `hooks/register.tsx` |
| Threads that are not urgent also come while the person uses the chat, such as with their next message or at the end of a turn | Planned (D-7H0P) | `giveAsked` and `PAUSE_MS` in the ledger |
| An agent that handed in, and only has a command left, does not hold threads back | Planned (D-7H0P: whether or not agents work) | `hasAgentAtWork` in the ledger's `hooks/register.tsx` |
| A thread that waits: say what for, such as "goes to the terminal session once it is idle for 2 minutes; it works now" | Proposed | The Threads tab; what it says today is "when its work allows" |
| The bottom line: each session's context, with its own agents | Proposed, to be joined with `ps-2ps3` | `orchestrator` in the same file |
| Two sessions in one main checkout | Investigation | Not known yet |
| The rest of the Zed trial | Investigation | None |
| `foreman run --then`: say that exit 0 means handed over, not passed | Proposed | The message and `--help` |
| `--if-failed` for a measurement: say that its notes do not come for an exit code, or refuse it | Proposed | `Given::read` or `hand` in `foreman/src/handover.rs` |
| The limit: say when it was last heard, apart from when it resets, such as "week 94% (heard 14:59) · starts anew Dec 31, 13:00" | Proposed, small | `foreman/src/limits.rs`, which keeps no time |
| A model's own limit, such as Fable's: show it once Claude Code gives it to plugins | Investigation | None yet; the plugin API gives `seven_day` only, as seen here |
| "has run for 3 min" after 4 min: round it as the limit is named | Proposed, small | The message for exit 75 |
| `foreman run`: warn of a lost exit code only where there is a pipe | Proposed | The closing message; whether a pipe can be told is not known |

## Changes to this document

- 2026-12-29: first draft, from the trial. D-78DM and D-2Y4Y decided. A way around the limit on compaction was found, and D-B35A, which replaces D-78DM, was decided. Two points on plans and what the board shows of two sessions added. The other screens, Zed's chat and how threads are delivered added. The trial of the jobs added; the timing of threads decided with D-7H0P, and the way into plan P-2 with D-P37V. The trial is done but for a compaction that comes by itself. Reviewed by the terminal session: five corrections taken in.
