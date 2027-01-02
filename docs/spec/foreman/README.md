# foreman's specification

What must always hold in foreman, the platform with all its modules, such as the ledger, the reviews and the line. In which programs and
plugins it is delivered is not said here (ARC-14). Each rule has a name, such as LED-5, and says why. Where the code does otherwise, the
code is wrong until the rule is changed.

Read in this order. Each part begins with its idea in a few sentences, and the rules follow from that.

| Part | What it says | Rules |
| --- | --- | --- |
| **0xx** | **The architecture** | |
| [010 The ideas that all parts build on](010-guiding-ideas.md) | What decides, what is kept, who may do what; the part to read first | ARC |
| [020 Roles, places and shifts](020-roles-and-places.md) | What a role is, how many may hold one at once, and how they come and go | ROL |
| [030 Capabilities](030-capabilities.md) | What can be done, who may do it, and what happens where something is missing | CAP |
| [040 Deciding on events](040-deciding-on-events.md) | Who decides how work goes on, by what, and the questions by which something goes up | ESC |
| [050 Hosts](050-hosts.md) | What foreman needs of the programs that agents live in, and what is special to one | HST |
| [060 The public API](060-the-public-api.md) | What somebody outside can rely on, and how it is documented and versioned | API |
| **1xx** | **The work** | |
| [110 Who is at work, and when something is over](110-at-work-and-over.md) | The words that all others use; when work begins, waits and ends | END |
| [120 Folders and steps](120-folders-and-steps.md) | Who holds a folder, and how a piece goes from step to step | FLD, STP |
| [130 Registered intent](130-registered-intent.md) | What an agent says before it does it, and what nobody said | INT |
| [140 Tickets and the plan](140-tickets-and-the-plan.md) | What is to be done, how it hangs together, who keeps it, and how it is moved and archived | TKT |
| **2xx** | **Its results** | |
| [210 When a result counts](210-what-counts.md) | For which code a check or a review counts; faults put in on purpose | CNT |
| [220 Reviews](220-reviews.md) | What a review is, and what becomes of its findings | REV |
| **3xx** | **The person** | |
| [310 Whose words count](310-whose-words.md) | What is the person's word, and what may approve something | WRD |
| [320 The ledger](320-the-ledger.md) | Decisions and questions: whose they are, and how long they stay | LED |
| [330 Who is told what](330-who-is-told.md) | Who hears of something, how and when; warnings | TLD |
| [340 Messages](340-messages.md) | Questions and instructions to a role, and the order in which they are taken up | MSG |
| **4xx** | **The computer** | |
| [410 The line](410-the-line.md) | How jobs wait for their turn, and what limits them | LIN |

## Planned, and not yet agreed

Drafts for features that are on the plan. They rest on the parts above, and change nothing in them: each says at its end what it would change
elsewhere, and what is for the person to decide. Nothing is built by them before the person has said yes to the part.

| Part | What it says | Rules |
| --- | --- | --- |
| [150 Budgets, and how important a piece is](150-budgets-and-importance.md) | How much may go on at once and be used, and how much care a piece is worth | BUD |
| [160 Workflows](160-workflows.md) | The sorts of step: also one that waits for a yes, a workflow for a wave, steps after the joining, tests known to fail | WFL |
| [350 Reminders](350-reminders.md) | What somebody wants to be told later, for whom, and when it comes | RMD |
| [420 The disk](420-the-disk.md) | How foreman notices that it fills up, and what can be cleaned up | DSK |
| [510 Settings](510-settings.md) | Where they stand, what holds, how they are changed, and the window for them | SET |
| [520 Screens and commands](520-screens-and-commands.md) | What holds for every screen, key and typed line, also on the phone | SCR |

**The numbers.** The first digit is the subject, and the gaps are for parts to come. Below 100 is the architecture, which all others build
on. A file keeps its number, and a rule keeps its name: one that falls away is not given again.
