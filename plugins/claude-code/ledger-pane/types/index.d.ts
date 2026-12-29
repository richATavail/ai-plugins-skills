/** Where an item was first recorded. */
export type Source =
  // A `bd` command the session ran.
  | 'shell'
  // A question put to the person through the AskUserQuestion dialog.
  | 'question'
  // A question dialog that closed by itself while the person was away.
  | 'timeout'
  // Claude, through the `record_decision` tool.
  | 'tool'
  // The person, from the pane.
  | 'pane'

/** What every item carries, whichever kind it is. */
export type ItemCommon = {
  // The project's root: the repository root, else the session's root.
  project: string
  // The tracker a ticket belongs to, by its lowercase name: `bd` for a bead.
  // Empty for a decision, which only the ledger holds.
  tracker: string
  // `D-` and four base32 characters for a decision; the ID its tracker gave
  // a ticket.
  id: string
  // The ledger session it is filed under (`S-` and four base32 characters).
  // Its topic is the ledger session's, so moving a session moves its items.
  ledgerSession: string
  title: string
  source: Source
  // The session that first recorded it: a Claude Code session's ID, or `mcp:`
  // and an ID for a chat of another agent's. One not this session's reads as
  // carried over.
  sessionId: string
  // ISO 8601, UTC.
  createdAt: string
  updatedAt: string
  // When it left the outstanding group; null while it is outstanding, which
  // is what says so for either kind.
  settledAt: string | null
}

/** A decision's standing: waiting on the person, answered, or abandoned. */
export type DecisionStatus = 'open' | 'resolved' | 'dropped'

/**
 * The latest answer the person gave in the pane to an open
 * decision: an option pressed, or a reply they drafted from `Something
 * else…` and sent. An answer leaves the decision open until Claude, or the
 * other agent that raised it, judges
 * whether it settles it, so this is what the pane shows meanwhile.
 */
export type Answer =
  // An option pressed: its text as offered.
  | { kind: 'option'; option: string; at: string }
  // A reply the person wrote after `Answer: ` and sent: its text, whole.
  | { kind: 'reply'; text: string; at: string }

/**
 * An answer the person gave while answers are held (§5.7), which no agent
 * learns of until it is sent. One that no longer stands, its decision having
 * been reworded, is not sent, and is kept for the person alone to see.
 */
export type HeldAnswer = Answer & { stands: boolean }

/** Whether answers are held, and how many are that would be sent, in the whole ledger. */
export type Batch = { isOn: boolean; held: number }

/** A decision: the ledger is where its truth lives. */
export type DecisionItem = ItemCommon & {
  kind: 'decision'
  status: DecisionStatus
  // The choices offered, in the order offered; empty when none were.
  options: string[]
  // The answer once resolved, or the reason once dropped; either may be
  // null when none was given.
  resolution: string | null
  // The bead it was promoted to with `bd create --type=decision`.
  promotedTo: string | null
  // The latest answer sent from the pane while the decision is open; null
  // when none was, and always null once it is settled. An answer sent
  // before the latest edit or reopening is put aside by it and not shown.
  answer: Answer | null
  // What they said that is held and not sent; null when nothing is. Never
  // for an agent to read.
  held: HeldAnswer | null
  // When Claude last changed its title or options with `edit`; null when
  // it never has.
  editedAt: string | null
}

/**
 * A decision as the person read it when they began a reply or a resolution:
 * it may be settled or reworded while they type. `raiser` is the session that
 * raised it, and `editedAt` when it had last been edited.
 */
export type AsRead = ItemKey & { raiser: string; editedAt: string | null }

/**
 * A reply or a resolution being typed to such a decision. `draft` is what a refused one said,
 * to begin again from; while `isSaving`, it has been entered and is on its way.
 */
export type Replying = AsRead & { draft: string; isSaving: boolean }

/**
 * A ticket: an issue in some tracker, which holds its truth, the ledger a
 * cached title and status. A bead is a ticket whose tracker is `bd`.
 */
export type TicketItem = ItemCommon & {
  kind: 'ticket'
  // The tracker's own word (`open`, `in_progress`, `In Review`, …), or `gone`
  // for a bead `bd` no longer finds; empty when none was reported.
  status: string
  // Where the tracker shows it; null when no link was given.
  url: string | null
  // When the status was last reported, by the tracker or by Claude. ISO 8601,
  // UTC, as `checkedAt` is.
  reportedAt: string
  // When a command last asked the tracker, whether or not it answered; null
  // when none has.
  checkedAt: string | null
}

export type Item = DecisionItem | TicketItem

/** What the person or the agent said on a question; `isAsking` where the agent asked back. */
export type QuestionWords = { who: 'person' | 'agent'; words: string; isAsking: boolean; at: string }

/**
 * A question the person put down for the agent, to be answered when it suits
 * the work. It is in a topic, not in a ledger session, and is no {@link Item}:
 * nothing waits on the person in it.
 */
export type Question = {
  project: string
  // `Q-` and four characters.
  id: string
  // The topic's ID; null for none, and where that topic is gone.
  topic: string | null
  // The Claude chat that the person wrote it to, which alone gets it; null where it goes by its topic.
  chat: string | null
  // All that was said, the question itself first.
  said: QuestionWords[]
  isUrgent: boolean
  // Whether the person said something that the agent has yet to answer.
  waits: boolean
  // Whether the agent said something that the person has not opened.
  isNew: boolean
  // The bead it became; null when none.
  bead: string | null
  // The row of foreman's plan that has that bead, as foreman calls it.
  planRow: string | null
  // The Claude chat that was last given it; null when none was.
  toldTo: string | null
  // How much of what was said that chat was given, from the first on.
  told: number
  // Whether that was all.
  isTold: boolean
  // Whether its last message is held back, as the person is changing it.
  isHeld: boolean
  createdAt: string
  // When the person closed it, who alone may; null while it is open.
  closedAt: string | null
}

/**
 * Names one item: an ID is unique within its project and tracker only, since
 * two trackers may each have a `PROJ-41`. `tracker` is empty for a decision.
 */
export type ItemKey = { project: string; tracker: string; id: string }

/**
 * A flat, named group of ledger sessions the person chooses: a feature, a
 * subsystem, anything that keeps related work together. Topics do not
 * nest, and only the person creates, renames, merges, archives or clears
 * one.
 */
export type Topic = {
  project: string
  // `T-` and four base32 characters, unique within the project.
  id: string
  // Unique within the project, compared without regard to case.
  name: string
  // ISO 8601, UTC; null while the topic is active. An archived topic is
  // folded out of the project's view and offered for nothing.
  archivedAt: string | null
  createdAt: string
  // Also moved when a session is attached, so the topic question offers
  // the most recently used topics first.
  updatedAt: string
}

/** Names one topic: an ID is unique within its project only. */
export type TopicKey = { project: string; topic: string }

/**
 * How a ledger session got its name: the date it began; the plugin's own
 * words for a session it made (one an item was moved into, named after the
 * item, or one the first schema's sessions became); or the person's.
 */
export type NameSource = 'date' | 'prompt' | 'person'

/**
 * Where captured items are written. One belongs to at most one topic;
 * one in none is listed under the project's Unsorted group. Several Claude
 * Code sessions may write to one ledger session, each through its link.
 */
export type LedgerSession = {
  project: string
  // `S-` and four base32 characters, unique within the project.
  id: string
  // The topic's ID; null for Unsorted.
  topic: string | null
  name: string
  nameSource: NameSource
  // When the topic question was answered or dismissed; null until then,
  // which is while the question is put.
  topicAskedAt: string | null
  // The first prompt written into it, whole; null before one, and for a
  // session made without one; '' for one from before prompts were kept,
  // whose opening prompt is not on record and is never taken from a
  // later one.
  firstPrompt: string | null
  createdAt: string
  updatedAt: string
}

/** Names one ledger session: an ID is unique within its project only. */
export type SessionKey = { project: string; session: string }

/**
 * The tier the pane shows. `topic` null is the project's Unsorted group,
 * the sessions in no topic.
 */
export type TierPath =
  | { tier: 'all' }
  | { tier: 'project'; project: string }
  | { tier: 'topic'; project: string; topic: string | null }
  | { tier: 'session'; project: string; session: string }

/** One selectable row of the pane: a tier beneath the one shown, an item, or a question for the agent. */
export type RowKey =
  | { row: 'project'; project: string }
  | { row: 'topic'; project: string; topic: string | null }
  | { row: 'session'; project: string; session: string }
  | { row: 'item'; project: string; tracker: string; id: string }
  | { row: 'question'; project: string; id: string }

/** Names one question: its ID is unique within its project. */
export type QuestionKey = { project: string; id: string }

/**
 * What the person is writing to the agent: a new question in a topic, null
 * for none, or, with `of`, more on the question of that ID, or, with `before`
 * too, its last message anew, which was that. `draft` is what
 * one said that could not be saved, to begin again from; while `isSaving`, it
 * has been entered and is on its way.
 */
export type Asking = { project: string; topic: string | null; of: string | null; before?: string; draft: string; isSaving: boolean }

/** A tier the person may clear: everything beneath it is deleted. */
export type ClearTarget =
  | { tier: 'project'; project: string }
  | { tier: 'topic'; project: string; topic: string }
  | { tier: 'session'; project: string; session: string }

/** What a name typed in the pane is for. */
export type Naming =
  | { purpose: 'new-topic'; project: string }
  | { purpose: 'rename-topic'; project: string; topic: string }
  | { purpose: 'rename-session'; project: string; session: string }

/**
 * A tracker the person has given a status command, by name: the command's
 * arguments before they are filled in, and the addresses a ticket's link must
 * be under for it to be used in them.
 */
export type LiveTracker = { name: string; run: string[]; links: string[] }

/** What a tracker says of one of its issues now: the ledger caches the title and status. */
export type IssueState = { id: string; title: string; status: string }

/** What running one command printed, as a {@link CommandRunner} hands it back. */
export type CommandResult = {
  exitCode: number
  stdout: string
  stderr: string
  // Whether the runner kept only the start of a long output; left out by one
  // that keeps it all.
  isStdoutTruncated?: boolean
}

/**
 * Runs one command in `cwd` and returns what it printed; rejects when the
 * command could not be started at all. The plugin's runs it through
 * `$.process.run`; a test's answers from recordings. `env` adds to the
 * session's environment.
 */
export type CommandRunner = (
  argv: readonly string[],
  cwd: string,
  env?: Readonly<Record<string, string>>,
) => Promise<CommandResult>

/**
 * An issue tracker the ledger makes discoverable: it recognizes the
 * commands that create and change the tracker's issues, reads their IDs
 * from what those commands print, asks the tracker for an issue's current
 * state and for its full text, and creates the issue a decision is
 * promoted to. The tracker stays the issues' source of truth; the ledger
 * never changes an issue except by that promotion, which the person asks
 * for.
 *
 * Implementers hold no state: whatever they need of a project (its issue
 * prefix) is asked for through `prefix` and kept by the caller.
 */
export interface Tracker {
  // The tracker's name in messages to the person: `bd`.
  readonly name: string
  /**
   * Whether a shell command runs one of the tracker's commands that
   * create issues, and one that changes them; both false for a command
   * the ledger need not look at.
   */
  effectOf(command: string): { isCreating: boolean; isChanging: boolean }
  /**
   * Whether an issue in this state is still outstanding: which of its words
   * mean finished is the tracker's own.
   */
  isOpen(status: string): boolean
  /** The project's issue-ID prefix, or null where the tracker is not set up. */
  prefix(run: CommandRunner, project: string): Promise<string | null>
  /** The IDs of issues a creating command's output says it created. */
  createdIds(output: string, prefix: string | null): string[]
  /** Every ID of the project's prefix a changing command's output names. */
  mentionedIds(output: string, prefix: string): string[]
  /**
   * What the tracker says now of `ids`: the ones it found, leaving out the
   * ones it did not; or why it did not answer at all, which must never be
   * read as every issue being gone.
   */
  states(
    run: CommandRunner,
    project: string,
    ids: readonly string[],
  ): Promise<{ states: IssueState[] } | { failure: string }>
  /**
   * The issue's full text as the tracker prints it, or why it could not be
   * had. `isCut` when the runner kept only the start of it.
   */
  detail(run: CommandRunner, project: string, id: string): Promise<{ text: string; isCut?: boolean } | { failure: string }>
  /** Creates the issue made of a decision, or of a question as a task, and returns its ID, or why it could not. */
  create(
    run: CommandRunner,
    project: string,
    type: 'decision' | 'task',
    title: string,
    description: string,
  ): Promise<{ id: string } | { failure: string }>
}

/**
 * An expanded item's detail, held only while it is expanded: what the ledger
 * itself holds of the item, which is drawn from its row, or what its tracker
 * was asked for and has not answered, answered, or failed to.
 */
export type Detail = { key: ItemKey } & (
  | { shows: 'ledger' }
  | { shows: 'asking' }
  // As plain text, as `reason` is, which is one line. `isCut` when there was
  // more of it than is kept.
  | { shows: 'answer'; text: string; isCut: boolean }
  | { shows: 'failure'; reason: string }
)

declare module 'claude-code' {
  interface PluginState {
    'ledger-pane': {
      // Every project's items, topics and ledger sessions, as last read
      // from the database; the tier views are computed from these.
      items: Item[]
      topics: Topic[]
      sessions: LedgerSession[]
      // Every project's questions for the agent, newest first.
      questions: Question[]
      // The batch, which is one for the whole ledger.
      batch: Batch
      // This session's project root, as of its last link; null until its
      // first use links it.
      project: string | null
      // The ledger session this Claude Code session writes to.
      current: SessionKey | null
      // Why the database cannot be used, shown in the pane; null when it can.
      error: string | null
      // Why the last read of the ledger failed; null once one succeeds. Apart
      // from `error`, since a read that succeeds says nothing of a write that
      // did not.
      readError: string | null
      // Why the tracker did not answer the last refresh of bead states, so
      // the statuses shown may be stale; null once one succeeds. Kept apart
      // from `error`, which stays until the session starts again, so a
      // refresh that succeeds cannot clear a database failure with it.
      trackerFailure: string | null
      // The trackers the person has given a status command, as the settings
      // were last read: their tickets are asked about, so a status is dated
      // only when it is not their latest answer, and the person marks an open
      // one done only where the command cannot be run for it.
      liveTrackers: LiveTracker[]
      // What is wrong with the person's tracker settings, as last read; empty
      // when nothing is.
      settingsProblems: string[]
      // Where the copy of the ledger made before today's upgrade is and how
      // long it is kept; null on any other day.
      upgradeNotice: string | null
      // The tier shown; null is the session's own topic, or Unsorted.
      path: TierPath | null
      // The row the actions apply to.
      selected: RowKey | null
      // Settled items, finished sessions, archived topics and quiet
      // projects, which are otherwise folded into counts.
      isShowingSettled: boolean
      // Every outstanding item beneath the tier, rather than its tiers.
      isFlat: boolean
      // Whether the list of what each shown key does is open beneath the
      // key bar.
      isShowingHelp: boolean
      // The selected decision whose resolution is being typed.
      resolving: Replying | null
      // The decision of another agent's that a reply is being typed to.
      replying: Replying | null
      // The selected decision awaiting a y or x before it is promoted.
      promoting: ItemKey | null
      // A name being typed for a new topic, or a rename.
      naming: Naming | null
      // The ledger session whose topic is being picked.
      picking: SessionKey | null
      // The topic whose merge target is being picked.
      merging: TopicKey | null
      // The tier awaiting a y or x before it is cleared.
      clearing: ClearTarget | null
      // The settled item awaiting a y or x before it is cleared.
      clearingItem: ItemKey | null
      // The decisions whose held answers await a y or x before they are taken
      // back; null when none do.
      takingBack: ItemKey[] | null
      // The item whose detail is shown beneath its row.
      detail: Detail | null
      // Whether the questions for the agent are shown in place of the items.
      isAskingShown: boolean
      // The question for the agent being written, or what is written on one.
      asking: Asking | null
      // The question awaiting a y or x before a bead is made of it.
      beading: QuestionKey | null
      // The question that is shown whole beneath its row.
      opened: QuestionKey | null
      // Whether the shown session's opening prompt is unfolded in full.
      isPromptOpen: boolean
      // The item held to be moved, until m is pressed on where it goes or
      // the hold is cancelled; kept across navigation, which is how a
      // target is reached.
      moving: ItemKey | null
    }
  }
}
