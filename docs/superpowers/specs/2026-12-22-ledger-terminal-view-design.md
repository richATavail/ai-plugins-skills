# The ledger in a terminal of its own

Status: approved by the person, 2026-12-22. It follows
`2026-12-22-ledger-mcp-server-design.md`, whose program it adds to.

## Intent

The ledger is seen only in Claude Code's pane, inside a Claude session. A person
whose agent is Zed's, or who works in an editor with Claude in its side panel, has
to keep a Claude session open just to see what is waiting on them. This gives them
the ledger in any terminal: Zed's, JetBrains', VS Code's or one of its own.

Zed lets no extension draw a panel, so a terminal is also the only place there.

## Goals

- One command shows what is waiting on the person, whichever agent asked.
- They answer there, and the answer reaches the chat that asked, Claude's
  included, without their typing in it.
- It keeps itself current while other programs write to the ledger.
- Someone who knows the pane knows the view: the same tiers, words and keys.
- A person can make it their own: its layout, its background, and the color of each
  part.

## Non-goals

- **Replacing the plugin's pane.** It stays as it is.
- **Refreshing tickets.** The view asks a tracker for a ticket's text and shows it,
  but writes nothing it says: what was last heard, and the day, stay the plugin's
  to update until it moves onto this program.
- **Starting agents, or showing their chats.**
- **Windows, for now.** It comes with the plugin's move onto this program, for the
  plugin, server and view together (D-X3BE). What is written here is kept ready for
  it: no path is assumed to begin with `/`, and no command of Unix's is run. Built and
  tried on Windows 11 on 2026-12-23: it opened, answered and took replies.

## Approaches

**How Claude gets an answer given in the view** (D-BWQN):

1. **The chat that asked watches for it** (chosen). It is sent at once when that
   chat is running, and waits for it otherwise.
2. Told with the person's next prompt there. Simpler, but a chat that waits on
   the answer goes on waiting until they type in it.
3. Not answered from the view. It would then be a place to look and not to decide.

**What it is drawn with:** Ratatui, a Rust library for terminal programs. Drawing
with escape codes by hand would mean writing its layout, scrolling and redrawing
again. A web page would need a browser and a server.

## The view

`ledger-pane view [--database <path>]`. It opens at the project of the folder it is
started in, or at all projects when the ledger has nothing of that one.

```
 Ledger  All › harbor-app                         4 open decisions · 3 tickets
                                                │
 checkout                              3 ?  1 ● │  D-7QX1  open
  S-4KT2  Dec 22                                │
   ? D-7QX1  Which payment provider first?      │  Which payment provider should
   ? D-M3FA  Keep guest checkout?  answered: Yes│  we integrate first?
   ● jira SHOP-118  Refund rounding  In Review  │
                                                │   1  Stripe
 search                                0 ?  1 ● │   2  Adyen
  S-WW61  Dec 20                                │   3  Something else…
   ● hb-3fa  Index product names   in_progress  │
                                                │  Raised by Claude
                                                │  in S-4KT2 "Dec 22", Dec 22
 1-9 answer   r resolve   d drop   u up   s show done   ? help   q quit
```

This is the look chosen from three drawn (D-V3W2): one line between the parts and no
frames around them.

- **Two parts:** the list, and all the ledger holds of what is selected. In a
  terminal narrower than 100 columns, as an editor's side panel is, the detail
  opens beneath the selected row instead, as in the pane.
- **Tiers:** all projects, a project with its topics, a topic with its ledger
  sessions, and a session, as the pane has them. A project opens at its
  topics, each with how much waits in it: one may hold hundreds of items, as the
  person found when they tried it. `i` unfolds them to every outstanding item under
  its topic, and folds them again.
- **What waits** stands at the right of the top line: the open decisions and tickets of
  the tier the person is at, in the pane's words (`12 open decisions · 90 tickets`), or
  in the list's signs (`12 ?  90 ●`) where the words would cut the path short. It counted
  the whole project within a topic until the person took it for the topic's (D-BABM).
- **Colors** come from tags the person can set (see "Its looks"). None carries
  meaning alone: a mark or a word always says the same.
- **Mouse:** a click selects, a click on the selected row opens it, the wheel
  scrolls. A click on a decision's option answers with it, as its number does, and
  one on "Something else…" opens the field for a reply. An option past the eighth
  has no number, and is chosen by a click. The line at the top names every tier down
  to where the person is, and a click on one goes up to it, to the row they came
  from, as `u` does a tier at a time. The line at the bottom names the keys, and a
  click on one presses it, but for `1-9 answer` where the options are on the screen
  to be clicked themselves. A key takes no click until it has been there for half a
  second, since the one that confirms may take the place of the one just clicked,
  and none when what is selected changed while the button was down. Everything else can be done without a
  mouse.

| Key | Does |
|---|---|
| Arrows, `j` and `k`, Page Up and Down, Home, End | Move |
| Enter | Opens a tier, or goes into an item's detail |
| `1` to `9` | On a decision, answers with that option |
| `r` | Resolves a decision, with words or without; marks a ticket done, but not a bead, which `bd` speaks for |
| `d` | Drops a decision, with a reason or without; stops tracking a ticket, after `y` |
| `o` | Reopens a settled decision, or a ticket that is no bead |
| `m`, `x` | Take up an item and put it down elsewhere, and let it go: `2026-12-23-ledger-view-moving-design.md` |
| `u`, Backspace | Up a tier |
| `s` | Shows or hides what is done |
| `i` | Folds or unfolds a project's items |
| `v` | Switches between side by side and stacked, whatever the width and the settings say, until the view ends or `layout` is changed in the settings. What was being read stays on the screen |
| `?` | Lists the keys |
| Esc | Leaves a field or question; at the list, does nothing |
| `q`, Ctrl-C | Quits. In a field `q` is a letter |

**Answering.** An option is sent as it is pressed, as in the pane. `Something
else…` opens a field for a reply of several lines: Enter sends it, Alt-Enter or
Ctrl-J breaks the line. What was typed is kept until it is saved, and put aside it is
kept for that item and use until the view ends. An
answer to wording that changed since it was read is refused, and says so.

After either, a line says who gets it:

- a decision of Claude's: `Saved. The Claude chat that asked gets it now, or when
  you next open it.`
- another agent's: `Saved. The agent sees it the next time it uses the ledger; send
  it a message if it is waiting.`

**Keeping current.** Every second it looks whether the ledger changed, and reads it
again only then. What is selected stays so by its ID, and a field being typed in is
left alone. The ledger is opened for each read and write and closed after, as the
server does.

**Only what the person was looking at is acted on.** When what is selected goes or is
reworded by someone else, another item may be under the next key. So for 0.7 seconds
after, a key that acts does nothing and says so; each one refused begins that anew, so
that a key held down does not mark one ticket after another. A decision is settled, as
it is answered, only in the wording the person read. A click on an option goes by where
the option is, so it counts only when the same options of the same decision have been
in the same places for 0.7 seconds, whatever moved them: an agent, the wheel, or the
person's last answer. One refused says so in the line of keys, since a notice above
would move them again. The click counts when the button is let go on the option it was pressed on, so
that dragging over the words to select them answers nothing. The second click of a
double one, which is on the same option within half a second, does not answer again;
one on another option does.

**A ticket's text** is asked of its tracker and shown beneath what the ledger holds,
as the plugin's pane does (its design, §5.3 and §9.1): `bd show` for a bead, in its
project's folder, and for any other the `content` command that the person gave its
tracker in `~/.claude/ledger-pane/trackers.json`, in their home folder.

- It is asked for when a ticket is opened beneath its row, or has been selected for
  0.3 seconds beside the list, so that going through a long list starts no commands.
- Commands run in the background, at most three at once, for at most 15 seconds
  each. `Asking bd…` stands there meanwhile. One that takes longer is ended with all
  it started, and so are those still running when the view ends.
- A command has no terminal: one that would ask for a password there fails, rather
  than drawing over the view and taking the person's keys.
- A text is kept for a minute, and asked for anew when the person comes back after
  that; the old one stays until the new one is there.
- When it fails, the reason stands there; with no command for that tracker, nothing.
- The rules that keep a command the person's own are the plugin's, and shared cases
  hold both programs to them. A text is shown as plain text, 50,000 characters or
  1,000 lines of it at most.
- The `trackers_file` option of the plugin is not known here: the view reads the
  usual file.

**When there is nothing to show** it says why: no ledger yet, one that the plugin
must upgrade first, or one too new. It goes on looking, and never makes a ledger.

**The terminal is put back** as it was when the program ends, in whatever way. When its
terminal is closed the program ends too.

Text in the ledger may be anyone's, so nothing in it reaches the terminal but as
plain text, as the program's replies do now.

## Its looks

Every part that is drawn has a **tag**, and only a tag: no color is named in the
code that draws. What a tag looks like comes from the person's settings, and from
the built-in look where they set nothing.

| Tag | What it is on |
|---|---|
| `top` | The line at the top, with where one is |
| `list` | The list |
| `detail` | The details |
| `field` | A field being typed in, and a question asked |
| `keys` | The line of keys |
| `heading` | Names of projects, topics and ledger sessions |
| `border` | Lines around and between parts |
| `selected` | The selected row |
| `decision` | The mark and ID of an open decision |
| `ticket` | The mark and ID of an open ticket |
| `done` | What is settled |
| `answered` | An answer that waits for its agent |
| `muted` | Days, counts and other small print |
| `error` | What went wrong |

The first five are areas and give everything within them its color and background.
The others lie over the area they are in, and change only what they set: a
`decision` with a color and no background keeps the background of the `list`.
`selected` lies over all the others, or a decision's yellow would be lost on it.

`~/.claude/ledger-pane/view.toml`, which need not be there:

```toml
background = "transparent"   # or "opaque"
layout = "auto"              # or "side" or "stacked"

[colors]
decision = "yellow"
selected = { text = "black", background = "cyan", bold = true }
detail   = { background = "#1e1e2e" }
```

- **A color** is one of the terminal's sixteen by name, which follow its theme, or
  `#rrggbb`. `text`, `background`, `bold`, `dim`, `italic`, `underline` and
  `reverse` may be set. A color alone is the text's.
- **The built-in look** uses the terminal's sixteen only, so it suits light and dark
  themes alike.
- **`background`**: `transparent` lets the terminal's own show through and is the
  default. `opaque` paints one. An area that sets its own has it either way.
- **`layout`**: `auto` goes by the width, `side` keeps the details beside the list,
  and `stacked` beneath the row.
- **A change shows at once** in an open view, which looks at the file as it does at
  the ledger, so that colors can be tried.
- **A mistake costs only itself.** A tag or color it does not know is named in the
  view, and the built-in one is used.
- `NO_COLOR` leaves out every color and keeps the rest; the selected row is then
  drawn in reverse, as nothing else would show it.
- **The font and its size are the terminal's.** A program in a terminal cannot
  choose them. The marks and lines used are ones that common terminal fonts have.
- `ledger-pane view --looks` prints the settings in force, complete, to start a file
  from.

The settings are the person's own: none is read from a project's folder.

## How an answer reaches Claude

For a decision that a Claude chat raised, the view writes the answer as the pane
does, but as not yet told, addressed to that chat.

The plugin then does this in every interactive session, whether its pane is open
or not:

1. Every two seconds it looks whether the ledger's files changed, which starts no
   process, and only then reads the answers waiting for its own chat. It looks once
   when a session starts as well.
2. It takes one answer, marking it told in the same transaction, so that no other
   process with the same chat sends it too.
3. It sends it as a prompt, in the words an answer from the pane has now, with the
   person's other changes at its end. One that is dropped is marked as waiting
   again.
4. It sends the next only when that turn has ended. Two that arrive in one turn can
   have one of them passed over; seen in the trial.

**Which chat:** the one whose session ID raised the decision. One that Claude Code
carries on under a new ID counts as the same, found as its topic is now. An answer
whose chat is never opened again stays shown as awaiting it, and any other Claude
chat can read it with `query_ledger`.

A decision settled, reworded or reopened before the answer is sent makes it no
longer count, and it is not sent.

**With an older plugin** the chat is told, with the person's next prompt, that the
decision was answered but not how, and has to look it up. The README names the
version to use.

### Tried on 2026-12-22

A throwaway plugin that looked at a file every second, in Claude Code's terminal
version:

- An idle session, even one never given a prompt, began a turn within a second of
  an answer being written.
- Answers written before a session was opened were sent when it was.
- Two sent while a turn ran arrived together, and only the later was answered.

The same in a Claude chat in Zed:

- The answer began a turn within a second, and Claude's reply was shown. **Zed does
  not show the answer itself**, only the reply to it. That is accepted: the person
  has just given it in the ledger.
- One sent while Claude was replying to the person waited for the reply to end, and
  was then answered on its own. The chat went on as before.
- Zed had reopened an earlier chat, and that one was sent the answer too. So an
  answer that waits for a chat to be opened again can reach it there.

## The program

- **The rules stay in the library.** It gains what the person does: answering,
  settling, reopening, marking, untracking, and reading every project. Each is
  written as the plugin writes it, and tells whom the plugin tells.
- **The shared cases** in `contract/ledger-pane` gain a case for each, run by both
  programs.
- **The view knows no SQL**, and its state is kept apart from its drawing, so that
  what a key does is tested without a terminal, and what is drawn is tested on
  Ratatui's own test screen.
- **The database's schema does not change.**

This is also what the plugin needs of the program before it can be moved onto it.

## Stages

1. **Claude gets answers that wait** (plugin 2.5.0). Released first.
2. **The person's actions in the library**, with the shared cases.
3. **The view**, as above.
4. **A live trial** in a terminal, in Zed's terminal and in a narrow panel.

**After it is in use**, with a design of its own: moving items, topics, renaming,
continuing, clearing, and promoting to a bead.

## Checking it

- An answer from the view reaches the chat that asked, once, with two processes of
  that chat open; an answer to another agent's decision reaches no Claude chat.
- A chat that is busy, closed, or carried on under a new ID.
- The ledger changing while a reply is typed, and while a question is open.
- Hostile text in titles, options and names.
- Each tag drawn where the table says, no color outside a tag, and a settings file
  with mistakes in it.
- Terminals of 40 columns and of 200, and one resized while a field is open.
- The terminal after a normal end, a failure, and Ctrl-C.

## Calls made while writing this

These were not discussed; each can be changed:

- `ledger-pane view` as its name.
- A project opens at its topics, as the person asked after trying it with its items listed.
- Side by side from 100 columns; the detail beneath the row below that.
- The view asked no tracker, `bd` included, until the person missed the text the
  plugin shows (D-BPVS).
- An answer goes only to the chat that asked, however long that takes.
- Answering in the plugin's pane still goes to the session the pane is in.
- Fourteen tags and no themes by name: a file is a theme, and can be shared as one.
- The plugin's pane keeps its own `background` option and does not read this file.
- `d` on a ticket asks first here, since a slip in a list is easier than in the pane.
