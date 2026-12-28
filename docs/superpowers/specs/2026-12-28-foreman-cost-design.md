# foreman: what work costs on API billing

**Why:** where Claude is billed by use, as in a company's installation, foreman says nothing of cost: it reads only how much of a subscription's limits is used, and there are none. The person wants to see it, and to set a budget (D-QKWY, answered December 28).

## What Claude Code tells

`$.session.usage()` gives `cost.usd` for the session, and `$.agent.list()` gives it for each agent. Both are estimates at list prices, or at the company's where its managed settings have them. The session's holds its agents' already. Both start over at `/clear` and may do so in a new process.

## What is built

- **When it counts:** once the session's cost grows while Claude Code names no window of a subscription. A gateway's `spend_limit` is no subscription. If such a window is named later, what was counted of that session is taken out.
- **Shown:** on the board and the state page what today and this month cost over all projects, and this project's part; the coordinating session's own; each agent's; each piece's, from the agents on it. In the list of projects each one's month. `foreman cost` prints the days and the projects.
- **A budget:** `[cost]` `dollars_a_day` and `dollars_a_month`, only in `~/.claude/foreman.toml`, over all projects. Once reached, every session that is open says so to the person once, and one that coordinates work is told too. Nothing is stopped.
- **Every session counts,** also one that coordinates nothing, or a budget would mean little. Of such a one only its ID, project, day and dollars are kept. Without foreman's record nothing is.
- Always called an estimate, never the bill.

## Approaches

1. **Claude Code's own figure, added up in the record (chosen).** It knows the company's prices, fast mode, long prompts and searches.
2. Token counts from the transcripts, priced by a table in foreman. It would see earlier work, but go wrong with every new price.
3. The provider's billing interface. Exact, but late, and needs an administrator's key.

## Not in it

- Work before the new version is installed.
- What other programs spend, such as a review by another model; a review's own cost stands beside it where that is known.
- Holding agents or jobs back at the budget: for the round on what a subagent does.

## Calls made while building

- Amounts are kept in millionths of a dollar, so that sums are exact.
- A reading counts from the last one of the same run of the plugin; an older one that arrives late changes nothing.
- A piece's cost leaves out the coordinating session's, which cannot be parted fairly.
