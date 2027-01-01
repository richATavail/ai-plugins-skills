/**
 * The ledger pane: the outstanding decisions and tickets of the session's
 * work, organized as all projects → project → topic → ledger session, and
 * kept across sessions in one SQLite database (`store.ts`).
 *
 * Items arrive four ways: `bd` commands any loop of the session runs
 * (beads), the AskUserQuestion dialog (decisions, answered or not), the
 * `record_decision` tool Claude calls for decisions raised in prose, and the
 * `record_ticket` tool it calls for tickets of any other tracker.
 * Each is written to the ledger session this Claude Code session is
 * linked to. The person browses the tiers, works the items, and files
 * sessions under topics from the pane; what they change there is told to
 * Claude with their next prompt or answer. Claude reads the items back with the
 * `query_ledger` tool. A ticket's status is refreshed from its tracker: a
 * bead's from `bd`, another's by the command the person configured for it.
 *
 * Every capture hook runs the tool first and records afterwards, and a
 * failure to record is logged and shown in the pane, never raised: a
 * broken ledger must not block, alter or fail a tool call.
 */
import { atom, read, update } from 'claude-code'
import type { EngineInterface, PromptOrigin, Register, Timer } from 'claude-code'

import type {
  AsRead,
  Asking,
  ClearTarget,
  CommandResult,
  CommandRunner,
  DecisionItem,
  Detail,
  HeldAnswer,
  IssueState,
  Item,
  ItemKey,
  LiveTracker,
  Naming,
  Question,
  QuestionKey,
  RowKey,
  SessionKey,
  TicketItem,
  TierPath,
  TopicKey,
} from '../types'
import { LONGEST_KEPT_DAYS, copyOfToday, deleteExpired, keepCopy, listCopies } from './backups.ts'
import type { BackupTools } from './backups.ts'
import { BEADS } from './beads.ts'
import { askedQuestions, isAnswered, isMalformed, topicAnswer } from './capture.ts'
import type { DialogResult } from './capture.ts'
import { runFailure } from './commands.ts'
import {
  GONE,
  PROMPT_SECTION,
  TOOL_SCHEMA,
  answerLine,
  answerPlace,
  answerText,
  answersText,
  batchLine,
  batchNote,
  reminderText,
  replyText,
  clip,
  dayLabel,
  decisionDetail,
  detailLines,
  draftedReply,
  heldGone,
  heldText,
  isBead,
  isCarriedOver,
  isHeld,
  isOutstanding,
  isRaisedElsewhere,
  isSameItem,
  itemName,
  noteText,
  projectName,
  projectNamed,
  promotionDescription,
  namedAfter,
  rowLabel,
  settledText,
  toldTo,
  topicInstruction,
  toolRequest,
} from './model.ts'
import type { PlacedAnswer } from './model.ts'
import type { Request, Step } from './notify.ts'
import { isWholePath, windowsPath } from './paths.ts'
import { buildFor, homeFrom, isWindows, noBuildFor, programOf } from './program.ts'
import { goalsOf, labels } from './links.ts'
import type { Program } from './program.ts'
import { decisionsIn, decisionsText, isByNumber, typedAnswers, typedNote } from './decisions.ts'
import type { Asked, Taken, Typed } from './decisions.ts'
import {
  AGAIN,
  ASKED,
  DUE,
  GAP_MS,
  MOST_TRIES,
  NO_NOTIFICATIONS_FILE,
  RECORDED,
  REQUESTS_KEPT,
  TRIED,
  UNFINISHED,
  WAITS,
  WAKES,
  WAIT_MS,
  STEPS_FOLDER,
  STEPS_KEPT,
  answerWords,
  askText,
  isDue,
  isFromPerson,
  isOurs,
  isSendableBy,
  isWaiting,
  notificationsIn,
  notificationsWords,
  pushText,
  readSteps,
  requestFor,
  sentBy,
  stepsWords,
  wakeText,
} from './notify.ts'
import { QUERY_SCHEMA, lookupAnswer, queryAnswer, queryRequest } from './query.ts'
import * as store from './store.ts'
import type { Ledger, Runner, TicketState } from './store.ts'
import {
  breadcrumb,
  clearQuestion,
  clearSummary,
  countsOf,
  heldBeneath,
  homePath,
  isLive,
  isSameRow,
  moveTarget,
  parentPath,
  pathOf,
  questionsAt,
  recentTopics,
  sessionsIn,
  tierView,
  topicAt,
} from './tiers.ts'
import type { MoveTarget } from './tiers.ts'
import { OFF_WORDS, SWITCH_FILE, switchIn, switchedWords } from './switch.ts'
import { COPY_FOLDER, terminalWords } from './terminal.ts'
import { ANSWER_SCHEMA, answerRequest, beadOf, changeable, isLate, questionDetail, questionRow, replyWords, typedQuestion, whoGets } from './questions.ts'
import { PAUSE_MS, WOKEN, dueFor, isAnothers, newFrom, readSign, refusedAnswer, toldText, waitsFor } from './telling.ts'
import type { ChatSign, Coming, Place } from './telling.ts'
import { TICKET_SCHEMA, ticketDetail, ticketRequest } from './tickets.ts'
import type { TicketRequest } from './tickets.ts'
import { NO_SETTINGS, commandFor, isCheckable, liveTrackersOf, parseTrackers, plainContent, plainLine, plainReason, plainText, readContent, readStatus, ticketsToCheck } from './trackers.ts'
import type { Content, TrackerCommands, TrackerSettings } from './trackers.ts'
import { earlierSessions, endedAs, repositoryAt } from './whereabouts.ts'

const PANE = 'ledger'
const TOOL = 'record_decision'
const TOOL_NAME = 'mcp__ledger-pane__record_decision'
const TOOL_PATTERN = /^mcp__ledger-pane__record_decision$/
const QUERY_TOOL = 'query_ledger'
const QUERY_TOOL_PATTERN = /^mcp__ledger-pane__query_ledger$/
const ANSWER_TOOL = 'answer_question'
const ANSWER_TOOL_PATTERN = /^mcp__ledger-pane__answer_question$/
const TICKET_TOOL = 'record_ticket'
const TICKET_TOOL_PATTERN = /^mcp__ledger-pane__record_ticket$/
/** The tools Claude runs commands with: on Windows it has both. */
const SHELL_PATTERN = /^(?:Bash|PowerShell)$/
const SECTION_ID = 'ledger-pane:decisions'
const DB_FOLDER = '.claude/ledger-pane'
// The limit on one job of the ledger's program. Windows may look a new file
// over for some seconds before it first starts.
const PROGRAM_TIMEOUT_MS = 15_000
// The program copying itself may first wait 5 seconds for the old copy.
const INSTALL_TIMEOUT_MS = 30_000
const TRACKERS_FILE = 'trackers.json'
// The limit on one command of any tracker, bd's or the person's.
const TRACKER_TIMEOUT_MS = 15_000
/** How long the first use of a session may wait to learn where it belongs. */
const LOOKUP_TIMEOUT_MS = 2_000
// How many of the person's status commands run at a time.
const CHECKS_AT_ONCE = 4
const DAY_MS = 86_400_000
/** The longest a notification waits for one answer; the ledger's program is stopped before. */
const LONGEST_WAIT_MS = 20_000
/** The longest Claude waits for a read of the ledger beside what it asked for. */
const LONGEST_READ_MS = 4_000
/** From when on after it asked no such read is waited for: some builds of Claude Code end a hook after 10 seconds. */
const LAST_READ_MS = 8_000
/** How long a session goes between two looks for what other sessions and tools wrote. */
const LOOK_MS = 2_000

/** How long a message that the person is changing is held back before that is said again, well before it lapses. */
const HOLD_AGAIN_MS = 30_000

/** How often a chat says that it is open; the program counts one as closed after 100 seconds. */
const SIGN_MS = 30_000
/** How soon it is looked again whether a question that waits may go now: agents end, and other chats close, without a change to the ledger. */
const ASK_AGAIN_MS = 10_000
/** How long a press waits for a look that is sending something, which may itself wait for a turn to end. */
const SENT_WITHIN_MS = 2_000
// A Button draws two brackets and their padding around its label.
const BUTTON_CHROME = 6
// The topic pickers number their choices with the digit hotkeys.
const PICKABLE = 9

/**
 * A key the pane's bar shows: its letter, its label, what it does in a
 * line (shown on hover and listed by h), and what pressing it runs. `key`
 * names a Button a test or the engine must find again under a label that
 * changes.
 */
type ShownKey = { key?: string; hotkey: string; label: string; about: string; onPress: () => unknown }

const itemsAtom = atom({ plugin: 'ledger-pane', key: 'items' } as const, [])
const topicsAtom = atom({ plugin: 'ledger-pane', key: 'topics' } as const, [])
const sessionsAtom = atom({ plugin: 'ledger-pane', key: 'sessions' } as const, [])
const questionsAtom = atom({ plugin: 'ledger-pane', key: 'questions' } as const, [])
const batchAtom = atom({ plugin: 'ledger-pane', key: 'batch' } as const, { isOn: false, held: 0 })
const projectAtom = atom({ plugin: 'ledger-pane', key: 'project' } as const, null)
const currentAtom = atom({ plugin: 'ledger-pane', key: 'current' } as const, null)
const errorAtom = atom({ plugin: 'ledger-pane', key: 'error' } as const, null)
const readErrorAtom = atom({ plugin: 'ledger-pane', key: 'readError' } as const, null)
const trackerFailureAtom = atom({ plugin: 'ledger-pane', key: 'trackerFailure' } as const, null)
const liveTrackersAtom = atom({ plugin: 'ledger-pane', key: 'liveTrackers' } as const, [])
const settingsProblemsAtom = atom({ plugin: 'ledger-pane', key: 'settingsProblems' } as const, [])
const upgradeNoticeAtom = atom({ plugin: 'ledger-pane', key: 'upgradeNotice' } as const, null)
const pathAtom = atom({ plugin: 'ledger-pane', key: 'path' } as const, null)
const selectedAtom = atom({ plugin: 'ledger-pane', key: 'selected' } as const, null)
const settledAtom = atom({ plugin: 'ledger-pane', key: 'isShowingSettled' } as const, false)
const flatAtom = atom({ plugin: 'ledger-pane', key: 'isFlat' } as const, false)
const helpAtom = atom({ plugin: 'ledger-pane', key: 'isShowingHelp' } as const, false)
const resolvingAtom = atom({ plugin: 'ledger-pane', key: 'resolving' } as const, null)
const replyingAtom = atom({ plugin: 'ledger-pane', key: 'replying' } as const, null)
const promotingAtom = atom({ plugin: 'ledger-pane', key: 'promoting' } as const, null)
const namingAtom = atom({ plugin: 'ledger-pane', key: 'naming' } as const, null)
const pickingAtom = atom({ plugin: 'ledger-pane', key: 'picking' } as const, null)
const mergingAtom = atom({ plugin: 'ledger-pane', key: 'merging' } as const, null)
const clearingAtom = atom({ plugin: 'ledger-pane', key: 'clearing' } as const, null)
const clearingItemAtom = atom({ plugin: 'ledger-pane', key: 'clearingItem' } as const, null)
const takingBackAtom = atom({ plugin: 'ledger-pane', key: 'takingBack' } as const, null)
const detailAtom = atom({ plugin: 'ledger-pane', key: 'detail' } as const, null)
const movingAtom = atom({ plugin: 'ledger-pane', key: 'moving' } as const, null)
const askingShownAtom = atom({ plugin: 'ledger-pane', key: 'isAskingShown' } as const, false)
const askingAtom = atom({ plugin: 'ledger-pane', key: 'asking' } as const, null)
const beadingAtom = atom({ plugin: 'ledger-pane', key: 'beading' } as const, null)
const openedAtom = atom({ plugin: 'ledger-pane', key: 'opened' } as const, null)
const promptOpenAtom = atom({ plugin: 'ledger-pane', key: 'isPromptOpen' } as const, false)

// The tracker beads come from; the only place the hooks name it.
const TRACKER = BEADS

// Set at session start, and again after a reload runs it anew. `dbPath`
// stays null when the database could not be opened, which turns every
// capture off.
let dbPath: string | null = null
// The build of the ledger's program for this machine, and whether that is
// Windows, set at session start.
let programPath: string | null = null
let onWindows = false
// The Claude Code session the current link was made for. A `/clear` goes
// on under a new ID without a session start, so it is compared before each
// capture (`ensureCurrent`).
let sessionId = ''
/**
 * What ties this session to the ledger: its ID and its root when it was made,
 * and the ledger session it writes to. A desktop spare starts in a folder of
 * its own and is taken up in a project without a session start, and `/cd`
 * moves the root too, so the root is compared as the ID is.
 */
type Link = { id: string; root: string; key: SessionKey }

// The link now, null before the first use. Kept here as well as in the state,
// since a hook reads the state as of when it began.
let link: Link | null = null
// The making of the latest link, for the next to wait on.
let linking: Promise<unknown> = Promise.resolve()
// Whether a person is at the prompt, who can answer the topic question and whose
// messages count as theirs (`isPersons`): true for a session started under one, for
// a chat in an IDE (`isAdapterChat`), or once a client that draws has attached.
let isInteractive = false
// Whether this process works in the background (`isInBackground`), and whether
// the person has come to its chat: typed in its prompt box, recalled an entry of
// its history, written from the phone, attached an app, or answered in the pane or a dialog. Until they do, the chat is
// given none of their questions (`isUnattended`). Then it is theirs until the
// process ends, through a `/clear` and a resume too: whoever does that is there.
let isBackground = false
let hasCome = false
// Which process this is, in a chat in the background (`processOf`).
let ownProcess: string | null = null
// Whether the pane lets the terminal's own background show through: the
// `background` option's value at each load, which /ledger-background
// switches until the session ends or the plugin is loaded again.
let isTransparent = false
// The person's home folder, set at session start. Their tracker commands run
// there, so nothing in a project's folder is picked up by one.
let homeFolder: string | null = null
// Whether the person had turned the ledger off when the session started: then
// nothing here does anything but answer `/ledger`.
let isTurnedOff = false
// The `trackers_file` option at each load; empty for the default file.
let trackersFile = ''
// The trackers whose tickets a status command is asked about, as the settings
// were last read; `liveTrackersAtom` holds them for the pane to draw by.
let liveTrackers: ReadonlySet<string> = new Set()
// The refreshes under way by project, for another asked for meanwhile to wait
// on: bd's, which end with why bead statuses may be stale, and the
// configured trackers'. Apart, since a list of beads waits for bd only.
const beadRefreshes = new Map<string, Promise<string | null>>()
const configuredRefreshes = new Map<string, Promise<void>>()
// Reads of the ledger are numbered as they begin, and the one begun last is
// kept: one that ends after it may lack what was written between the two.
// `applying` puts them in the state one at a time. `files` is what the
// database's files were like just before that read (`ledgerFiles`), null when
// that could not be told, and `shownFiles` that of the read now in the state.
let readsBegun = 0
let newestRead: { turn: number; ledger: Ledger; files: string | null } = {
  turn: 0,
  ledger: { items: [], questions: [], topics: [], sessions: [], batch: { isOn: false, held: 0 } },
  files: null,
}
let shownFiles: string | null = null
let applying: Promise<unknown> = Promise.resolve()
// The session's looks for what others wrote, and whether one is under way.
let looks: Timer | null = null
// The plugin's version, for the help; empty while it is not known.
let ownVersion = ''
// The row the focus ring waits to move onto, and what tells it that the pane
// is being drawn with that row selected.
let awaitedRow: { key: RowKey; tell: () => void } | null = null
// How many times the ring has moved, but for being put where it already was.
let ringMoves = 0
let isLooking = false
// The last sign this chat gave of being open, the project of its root, and
// what else it said there.
let signed: { id: string; root: string; project: string; at: number; more: string } | null = null
// The latest writing of that sign, for the next to wait on: an older one that
// ended later would undo it.
let signing: Promise<unknown> = Promise.resolve()
// The chat that a `/clear` or a resume ended last, in place of which another goes on.
let leftChat: string | null = null
// What the chat is to a question of the person's: when its last turn began and
// when it ended, whether agents have worked for it, and its topic. Null for a
// chat nobody has used yet, and while a turn runs.
let usedAt: number | null = null
let quietSince: number | null = null
let hasLed = false
let ownTopic: string | null = null
// Since when the chat still has all it was told: its beginning here, or its last compaction.
let keepsSince: string | null = null
// The questions that wait in its project, as of the ledger's files then; null
// to read them again. `until` is when one more may wait, though nothing is
// written: it is held back until then.
let asked: {
  id: string
  files: string
  key: SessionKey
  names: ReadonlyMap<string, string>
  questions: readonly Question[]
  until: number
} | null = null
// When it is next looked whether one of them may go.
let askedNextAt = 0
// Those the chat was given and does not have, by ID; and whether it was
// compacted since they were last looked for.
const lost = new Set<string>()
let isCompacted = false
// The giving of questions that is under way.
let telling: Promise<void> | null = null
// The chat's ID and the ledger's files as answers were last sought; null to
// seek them whatever these are.
let sought: { id: string; files: string } | null = null
// The chat whose answers were last seen to.
let seenTo: string | null = null
// Whether an answer may be sent: not while a turn of the person's chat runs,
// nor from when one was sent until the turn it begins has ended, nor, once
// Claude Code would not take one, until a turn has.
let isTurnRunning = false
let isTurnAwaited = false
let isHeldBack = false
// The seeing to of waiting answers that is under way, how many acts of the
// person's in the pane are being handled that may send some, and those taken from the ledger
// that Claude does not have yet: to be sent, or to be left waiting again.
let sending: Promise<void> | null = null
let presses = 0
let inHand: { marks: readonly store.EventMark[]; isLeft: boolean } | null = null
// The decisions Claude was given several answers to, or words of the person's in a
// dialog, and has not named as it ended a turn since, and whether the turn they began is over: of those left
// open it is then reminded, once.
let toSettle: { decisions: readonly AsRead[]; isTurnOver: boolean } | null = null
// The chats this pane was beside until a `/clear`: what was given in it and
// waits goes to the one it is beside now.
let clearedChats: readonly string[] = []
// The chats that ended by going on as the one of this ID, once any is found;
// and the ID and awaited chats that none was found for since a turn last ended.
let carried: { id: string; from: readonly string[] } | null = null
let foundNone: string | null = null
// The questions a bead is being made of, by project and ID.
const beingMade = new Set<string>()
// What is typed in the field of a question, as `typedReply` is for a reply.
let typedAsking = ''
/** One waking of Claude: for which decisions, whether its prompt is in, and since when nothing held that back any more. */
type Waking = { ids: readonly string[]; isIn: boolean; freeSince: number | null }

// The decisions of this chat that the person is to be told of on their phone, with
// when each was first seen by a look, null before; and when that was last done or tried.
const untold = new Map<string, number | null>()
// Those of them that a notification under way is about.
const beingTold = new Set<string>()
// One that Claude is sending now, with when a look first saw it.
let claudeSends: { seenAt: number | null } | null = null
// Those that Claude was woken for, until the turn ends that the prompt went into.
let woken: Waking | null = null
// The prompt that wakes Claude and has not entered yet, also where its decisions
// were called off since: Claude would read a second one right after it.
let entering: Waking | null = null
// Whether the turn that begins next was begun by such a prompt alone, in an idle
// chat: the person does not use the chat by it.
let isWakingTurnNext = false
// Whether Claude Code answered last that no notification can be sent here. Claude
// is not asked for one then: each try of its costs, and the plugin's own shows as
// well when one gets through again.
let isNoneSendable = false
// What Claude was given to send, the newest last: one that it sends tells of
// the decisions in its request, and of no others that wait.
let requests: readonly Request[] = []
// Those called off, which Claude may send all the same if it was asked before.
const calledOff = new Set<string>()
// How many notifications failed in a row.
let failedTries = 0
// By what they are told: a timer of its own, so that nothing else the plugin
// looks for can hold it up; it runs only while one is to be told.
let pushes: Timer | null = null
// What became of each, step by step, the newest last; and the end of what was
// last written of that. In a file too, since a plugin loaded again forgets.
// By the chat it was in, as another may go on in this process.
const stepsOf = new Map<string, { steps: readonly Step[]; isRead: boolean }>()
// The question and the chat of each decision that was to be told, so that it can be though the ledger does not answer.
const recorded = new Map<string, { title: string; chat: string }>()
let noting: Promise<void> | null = null
// `before` is there while it is not known yet whether one goes out: what stands again where none does.
let lastTold: { at: number; restMs: number; before?: { at: number; restMs: number } | null } | null = null
// The decisions that were printed in this chat, with when each had last been
// edited: the number of an option says nothing once the options are others.
const listed = new Map<string, string | null>()
// The message that is held back, as the person is changing it, and since when;
// and the end of what was last done about that.
let heldMessage: { key: QuestionKey; before: string; at: number } | null = null
let holding: Promise<void> = Promise.resolve()
// Each project's issue prefix, or null where the tracker gave none.
const prefixes = new Map<string, string | null>()

const now = (): string => new Date().toISOString()

/**
 * The ledger's own program, as {@link Program} says, stopped after `timeoutMs`.
 * It starts in the plugin's folder, where it lies itself: the shell's may have
 * been deleted, as a removed worktree is, and nothing starts there. The paths
 * it is given are whole.
 */
const programIn = ($: EngineInterface, timeoutMs = PROGRAM_TIMEOUT_MS): Program =>
  programOf(async (job, input) => {
    if (programPath === null) throw new Error('it is not known which build to run')

    return $.process.run([programPath, 'plugin', job], { cwd: $.plugin.root, stdin: input, timeoutMs })
  })

/** Runs scripts on the ledger, wherever it is when each is run. */
function runner($: EngineInterface): Runner {
  return async sql => {
    if (dbPath === null) throw new store.LedgerDbError('the database is not open')

    return store.runnerOn(programIn($), dbPath)(sql)
  }
}

/** A folder's path as the ledger writes it, however the host or git gave it. */
const written = (path: string): string => (onWindows ? windowsPath(path) : path)

/** The version of this plugin, by its own manifest; empty where that cannot be read. */
const versionOf = async ($: EngineInterface): Promise<string> => {
  try {
    const { version } = JSON.parse(String(await $.fs.read(`${$.plugin.root}/.claude-plugin/plugin.json`))) as { version?: unknown }

    return typeof version === 'string' ? version : ''
  } catch {
    return ''
  }
}

/** The session's root, as the ledger writes it. */
const rootOf = async ($: EngineInterface): Promise<string> => written(await $.session.root())

/** Runs one tracker command through `$.process.run`, as {@link CommandRunner} says. */
async function runCommand(
  $: EngineInterface,
  argv: readonly string[],
  cwd: string,
  env: Readonly<Record<string, string>> | undefined,
): Promise<CommandResult> {
  const ran = await $.process.run([...argv], { cwd, timeoutMs: TRACKER_TIMEOUT_MS, ...(env === undefined ? {} : { env: { ...env } }) })
  return { exitCode: ran.exitCode, stdout: ran.stdout, stderr: ran.stderr, isStdoutTruncated: ran.isStdoutTruncated }
}

function commands($: EngineInterface): CommandRunner {
  return (argv, cwd, env) => runCommand($, argv, cwd, env)
}

/**
 * Records a failure where the person can find it: the debug log always,
 * and the pane, which shows the latest one.
 */
async function fail($: EngineInterface, where: string, error: unknown): Promise<void> {
  const message = error instanceof Error ? error.message : String(error)
  $.ui.log(`ledger-pane: ${where}: ${message}`, { to: 'debug' })
  await update($, errorAtom, () => `${where}: ${message}`)
}

/**
 * An item as it may be shown or given to Claude. What was written of it may
 * be from a version that kept what a terminal acts on, or from bd as it came.
 */
const plainItem = (item: Item): Item =>
  item.kind === 'ticket'
    ? { ...item, title: plainLine(item.title), status: plainLine(item.status) }
    : { ...item, title: plainText(item.title), held: plainHeld(item.held) }

/** A held answer as it may be shown: it was typed or pasted, or is an option some agent wrote. */
const plainHeld = (held: HeldAnswer | null): HeldAnswer | null =>
  held === null ? null : held.kind === 'option' ? { ...held, option: plainText(held.option) } : { ...held, text: plainText(held.text) }

/** A question as it may be shown: what was said may have been pasted. */
const plainQuestion = (question: Question): Question => ({
  ...question,
  said: question.said.map(one => ({ ...one, words: plainText(one.words) })),
  planRow: question.planRow === null ? null : plainLine(question.planRow),
})

/** The ledger as last read, from the state the pane draws from. */
async function ledgerOf($: EngineInterface): Promise<Ledger> {
  return {
    items: await read($, itemsAtom),
    questions: await read($, questionsAtom),
    topics: await read($, topicsAtom),
    sessions: await read($, sessionsAtom),
    batch: await read($, batchAtom),
  }
}

/**
 * Tells the person who comes to a chat that their answers are held, as last
 * read: they may have turned it on yesterday, and wonder that nobody answers.
 */
function noteBatch($: EngineInterface): void {
  const note = batchNote(newestRead.ledger.batch)
  if (note !== null) $.ui.toast(note)
}

/**
 * Puts what read number `turn` found in the state the pane draws from, or,
 * when a later read has ended already, what that one found. It is written
 * even then: a hook reads the state as of when it began, but for its own
 * writes, so the caller would otherwise go on with an older ledger. A tier
 * shown that no longer exists (cleared, merged, pruned) sends the pane home.
 */
async function applyRead($: EngineInterface, turn: number, found: Ledger, files: string | null): Promise<void> {
  const before = newestRead.ledger.items
  if (turn > newestRead.turn) newestRead = { turn, ledger: found, files }
  const { ledger, files: readFiles } = newestRead
  // Read just before it is opened and again at every change, an open pane
  // misses no answer that was sent before its decision was settled.
  if (await isPaneOpen($)) for (const words of heldGone(before, ledger.items)) $.ui.toast(words)
  await update($, itemsAtom, () => ledger.items.map(plainItem))
  await update($, questionsAtom, () => ledger.questions.map(plainQuestion))
  await update($, topicsAtom, () => ledger.topics)
  await update($, sessionsAtom, () => ledger.sessions)
  await update($, batchAtom, () => ledger.batch)
  await update($, pathAtom, path => (path !== null && !isLive(ledger, path) ? null : path))
  shownFiles = readFiles
}

/**
 * The size and modified time of the database at `path` and of its `-wal`
 * file, one of which every write changes and no read does. A read may make
 * an empty `-wal` file and some builds of SQLite remove it afterwards, so an
 * empty one counts as none; rejects when the database itself cannot be
 * looked at.
 */
async function ledgerFiles($: EngineInterface, path: string): Promise<string> {
  const database = await $.fs.stat(path)
  const wal = await $.fs.stat(`${path}-wal`).catch(() => null)

  return [database, wal].map(file => (file === null || file.size === 0 ? 'none' : `${file.size}:${file.mtimeMs}`)).join(' ')
}

/**
 * Reads every project's items, topics and ledger sessions into the state
 * the pane draws from, which on return is as new as this read or newer.
 * False when the database could not be read, which leaves the state as last
 * read: good enough to draw, with the error beside it, but not to answer
 * Claude from. The next read that succeeds takes that error away.
 */
async function reload($: EngineInterface): Promise<boolean> {
  if (dbPath === null) return false
  readsBegun += 1
  const turn = readsBegun
  // Before the read, so that a write during it is still seen as a change.
  const files = await ledgerFiles($, dbPath).catch(() => null)
  try {
    const ledger = await store.load(runner($))
    // After the one before, whether or not that one could be written.
    const applied = applying.then(() => applyRead($, turn, ledger, files))
    applying = applied.catch(() => undefined)
    await applied
    await update($, readErrorAtom, () => null)
    return true
  } catch (error) {
    const message = `reading the ledger: ${error instanceof Error ? error.message : String(error)}`
    $.ui.log(`ledger-pane: ${message}`, { to: 'debug' })
    await update($, readErrorAtom, () => message)
    // Set last, since a read that ended meanwhile sets it too: whatever this
    // one was for, the open pane's next look reads again.
    shownFiles = null
    return false
  }
}

/** Runs a command that looks up where a session belongs, for `whereabouts.ts`. It names the folder it asks about, and starts in one that is there. */
const lookups = ($: EngineInterface): CommandRunner => async argv =>
  $.process.run([...argv], { cwd: $.plugin.root, timeoutMs: LOOKUP_TIMEOUT_MS })

/**
 * The project a session's root is in: its repository, else the root itself.
 * The host answers for the folder the shell is in, which a `cd` may have left
 * in a repository nested in the project, so it is asked only when that is the
 * root too, and `git` is asked of the root otherwise.
 *
 * On Windows the ledger's program is asked instead. A folder opens there in
 * whatever letter case it is typed, and the program finds its true name, as it
 * does for other agents' items; else one project would be two.
 */
async function projectAt($: EngineInterface, root: string): Promise<{ root: string; remote: string | null }> {
  if (onWindows) {
    try {
      return (await programIn($)('project', { folder: root })) as { root: string; remote: string | null }
    } catch (error) {
      // Filed by the host's word for it, which may be a second name for it.
      await fail($, 'finding the project', error)
    }
  }
  const isShellThere = written(await $.session.cwd()) === root
  const repo = isShellThere ? await $.session.repo() : await repositoryAt(lookups($), root)

  return { root: written(repo?.root ?? root), remote: repo?.remote ?? null }
}

/**
 * The topic a session new to the ledger begins in, when it carries on a
 * conversation the ledger has already filed; null when it does not, or that
 * cannot be told, and the person is then asked as for any new session.
 */
async function topicCarried($: EngineInterface, project: string, id: string) {
  const earlier = await earlierSessions(programIn($, LOOKUP_TIMEOUT_MS), await claudeFolder($), id)

  return earlier.length === 0 ? null : store.carriedTopic(runner($), project, earlier)
}

/** Where Claude Code keeps what is its own, transcripts among it. */
const claudeFolder = async ($: EngineInterface): Promise<string> => (await $.env.get('CLAUDE_CONFIG_DIR')) || `${homeFolder}/.claude`

/**
 * Which of the chats `awaited`, that answers or questions wait for, are this one: itself, or
 * those that ended by going on under its ID, by way of others or not. Those are
 * looked for only when one waits for some other chat, since that reads
 * transcripts, and again after a turn when none is found, since one may not
 * have been written yet.
 */
async function ownAmong($: EngineInterface, id: string, awaited: readonly string[]): Promise<readonly string[]> {
  const own = awaited.filter(chat => chat === id)
  const others = awaited.filter(chat => chat !== id)
  if (others.length === 0) return own
  if (carried?.id !== id) {
    const asked = [id, ...others].join(' ')
    if (foundNone === asked) return own
    const [program, folder] = [programIn($, LOOKUP_TIMEOUT_MS), await claudeFolder($)]
    const from: string[] = []
    for (const one of chain(id, from)) {
      const ended = await endedAs(program, folder, one, await earlierSessions(program, folder, one))
      from.push(...ended.filter(earlier => earlier !== id && !from.includes(earlier)))
    }
    if (from.length === 0) {
      foundNone = asked
      return own
    }
    carried = { id, from }
  }
  const { from } = carried

  return [...own, ...others.filter(chat => from.includes(chat))]
}

/** `first`, then each of `more`, those added on the way too. */
function* chain(first: string, more: readonly string[]): Generator<string> {
  yield first
  yield* more
}

/** The link, when it is the one a session of this ID with this root needs. */
const linkFor = (id: string, root: string): Link | null => (link?.id === id && link.root === root ? link : null)

/**
 * The ledger session this Claude Code session writes to, linked on first
 * use rather than at session start, so a desktop spare that is never taken
 * up leaves nothing behind. It is linked anew when the session's ID has
 * changed since the last link (a `/clear`), or its root has moved (a spare
 * taken up, a `/cd`). A new ledger session goes in no topic, or where the
 * conversation it carries on was ({@link topicCarried}). Null while the
 * ledger cannot be used.
 *
 * Several hooks may need the link at once, and making it takes a while, so
 * it is made by one at a time and the others then find it. It is kept only
 * once it is whole: until then nothing may be written under the old one.
 */
async function ensureCurrent($: EngineInterface): Promise<SessionKey | null> {
  if (dbPath === null) return null
  const found = linkFor(await $.session.id(), await rootOf($)) ?? (await inTurn(() => makeLink($)))

  return showLink($, found)
}

/** Runs a step that changes the link once those before it have ended, however they did. */
function inTurn<T>(step: () => Promise<T>): Promise<T> {
  const taken = linking.then(step)
  linking = taken.catch(() => undefined)

  return taken
}

/**
 * Links the session as it is by now, unless another hook has just done so.
 * `topic` is where a new ledger session goes when that is already known, null
 * for Unsorted; left out, it is looked for.
 */
async function makeLink($: EngineInterface, topic?: string | null): Promise<Link> {
  const id = await $.session.id()
  const root = await rootOf($)
  const found = linkFor(id, root)
  if (found !== null) return found
  const run = runner($)
  const at = now()
  let project = link?.root === root ? link.key.project : null
  if (project === null) {
    const place = await projectAt($, root)
    await store.ensureProject(run, place.root, place.remote, at)
    project = place.root
  }
  const isLookedFor = topic === undefined && !(await store.isLinked(run, project, id))
  const begins = (isLookedFor ? await topicCarried($, project, id) : null) ?? { topic: topic ?? null, topicAskedAt: null }
  const session = await store.linkSession(run, { project, claudeSession: id, name: dayLabel(at), ...begins }, at)
  // What bd failed to say of the project left is no warning about this one.
  if (link !== null && link.key.project !== project) await update($, trackerFailureAtom, () => null)
  link = { id, root, key: { project, session } }
  sessionId = id

  return link
}

/**
 * Puts a link in the state the pane draws from and returns its key. Another
 * hook may have made it, and this one reads the state as of when it began,
 * so what it goes on to read must be written by itself.
 */
async function showLink($: EngineInterface, { key }: Link): Promise<SessionKey> {
  const current = await read($, currentAtom)
  if (current?.project !== key.project || current.session !== key.session) await update($, currentAtom, () => key)
  if ((await read($, projectAtom)) !== key.project) await update($, projectAtom, () => key.project)

  return key
}

/** What `backups.ts` copies the ledger with. */
const backupTools = ($: EngineInterface): BackupTools => ({
  program: programIn($),
  database: path => store.ledgerFile(store.runnerOn(programIn($), path)),
  list: folder => $.fs.list(folder),
  remove: path => $.fs.remove(path),
})

/**
 * Says in the pane where today's copy of the ledger is, if there is one, and
 * deletes those whose time is up. The ledger is open and in use either way, so
 * what goes wrong here is only logged, and tried again by the next session.
 */
async function tendCopies($: EngineInterface, folder: string, retentionDays: number): Promise<void> {
  const tools = backupTools($)
  const at = new Date()
  try {
    const copies = await listCopies(tools, folder)
    const made = copyOfToday(copies, retentionDays, at)
    if (made !== null) {
      const until = `${dayLabel(made.keptUntil.toISOString())}, ${made.keptUntil.getFullYear()}`
      const notice = `The ledger was upgraded today. A copy from before is kept until ${until}: ~/${DB_FOLDER}/${made.name}`
      await update($, upgradeNoticeAtom, () => notice)
    }
    await deleteExpired(tools, folder, copies, retentionDays, at)
  } catch (error) {
    $.ui.log(`ledger-pane: looking after copies of the ledger: ${String(error)}`, { to: 'debug' })
  }
}

/**
 * Opens the database, copying it first when that means upgrading it, and
 * prunes what has aged out. The session's project
 * and ledger session are left to its first use (`ensureCurrent`): a desktop
 * spare starts in a folder of its own and may never be taken up.
 */
async function start($: EngineInterface, retentionDays: number): Promise<void> {
  sessionId = ''
  link = null
  sought = null
  isTurnRunning = false
  isTurnAwaited = false
  isHeldBack = false
  leaveChat()
  await update($, currentAtom, () => null)
  await update($, projectAtom, () => null)
  await update($, upgradeNoticeAtom, () => null)
  dbPath = null
  let machine
  try {
    machine = await $.session.machine()
  } catch (error) {
    await fail($, 'opening the ledger', `Claude Code does not say what it runs on: ${String(error)}`)
    return
  }
  const build = buildFor(machine)
  if (build === null) {
    await fail($, 'opening the ledger', noBuildFor(machine))
    return
  }
  programPath = `${$.plugin.root}/${build}`
  ownVersion = await versionOf($)
  onWindows = isWindows(machine)
  const home = await personsHome($, onWindows)
  if (home === undefined) {
    const name = onWindows ? 'USERPROFILE' : 'HOME'
    await fail($, 'opening the ledger', `${name} is not set, so there is nowhere to keep the database`)
    return
  }
  homeFolder = home
  // Left to run: asking the old copy its version may take seconds. The next
  // session tries again, and the person did not ask for this one.
  void installCopy($, true).catch((error: unknown) => {
    $.ui.log(`ledger-pane: updating the terminal's copy: ${String(error)}`, { to: 'debug' })
  })
  const folder = `${home}/${DB_FOLDER}`
  const path = `${folder}/ledger.db`
  await recallChat($, path).catch((error: unknown) => $.ui.log(`ledger-pane: reading the chat's own sign: ${String(error)}`, { to: 'debug' }))
  try {
    dbPath = path
    const run = runner($)
    await store.open(run, async version => {
      await keepCopy(backupTools($), folder, version, new Date())
    })
    await store.prune(run, new Date(Date.now() - retentionDays * DAY_MS).toISOString(), null)
    await update($, errorAtom, () => null)
    await update($, readErrorAtom, () => null)
  } catch (error) {
    dbPath = null
    await fail($, 'opening the ledger', error)
    return
  }
  await tendCopies($, folder, retentionDays)
  await loadSettings($)
  await reload($)
}

/**
 * Where the person's tracker settings are: the file the option names, else
 * the one beside the database. A relative name starts from the home folder:
 * from the working folder, a cloned repository could supply the file.
 */
function settingsPath(home: string): string {
  if (trackersFile === '') return `${home}/${DB_FOLDER}/${TRACKERS_FILE}`
  if (isWholePath(trackersFile)) return trackersFile

  return `${home}/${trackersFile.replace(/^~[\\/]/, '')}`
}

/**
 * What the settings file holds. None at the default place is no settings,
 * but one the person named and that is not there is a problem to show, as
 * one that cannot be read is.
 */
async function readSettings($: EngineInterface): Promise<TrackerSettings> {
  if (homeFolder === null) return NO_SETTINGS
  const path = settingsPath(homeFolder)
  try {
    return parseTrackers(await $.fs.read(path))
  } catch (error) {
    // A missing file rejects as an unreadable one does, so it is asked for.
    // One that may not even be looked for is there, as far as can be told.
    const isThere = await $.fs.exists(path).catch(() => true)
    if (isThere) return { ...NO_SETTINGS, problems: [`the file could not be read: ${plainReason(String(error))}`] }
    return trackersFile === ''
      ? NO_SETTINGS
      : { ...NO_SETTINGS, problems: [`trackers_file names a file that is not there: ${plainLine(path)}`] }
  }
}

/**
 * Reads the person's tracker settings anew, so an edit needs no restart, and
 * shows the pane which trackers are live and what is wrong with the rest.
 */
async function loadSettings($: EngineInterface): Promise<TrackerSettings> {
  const settings = await readSettings($)
  const live = liveTrackersOf(settings)
  liveTrackers = new Set(live.map(tracker => tracker.name))
  await update($, liveTrackersAtom, () => live)
  await update($, settingsProblemsAtom, () => settings.problems)

  return settings
}

/** The project's issue prefix, asked of the tracker once per project. */
async function prefixOf($: EngineInterface, project: string): Promise<string | null> {
  if (prefixes.has(project)) return prefixes.get(project) ?? null
  const prefix = await TRACKER.prefix(commands($), project)
  prefixes.set(project, prefix)

  return prefix
}

/**
 * What the tracker says now of `ids`, or why it did not answer. Its failure
 * is also shown in the pane, since every bead status the ledger shows may
 * then be stale, and the next answer clears it; but not for a project the
 * session has left meanwhile, which is not the one the pane warns about.
 */
async function statesOf(
  $: EngineInterface,
  project: string,
  ids: readonly string[],
): Promise<{ states: IssueState[] } | { failure: string }> {
  const answer = await TRACKER.states(commands($), project, ids)
  const failure = 'failure' in answer ? plainReason(answer.failure) : null
  if (failure !== null) $.ui.log(`ledger-pane: refreshing beads: ${failure}`, { to: 'debug' })
  if (link?.key.project === project) await update($, trackerFailureAtom, () => failure)
  if ('failure' in answer) return { failure: failure ?? '' }

  return { states: answer.states.map(bead => ({ ...bead, title: plainLine(bead.title), status: plainLine(bead.status) })) }
}

/**
 * What the ledger writes of the beads `asked` about, given the ones the
 * tracker `found`: its word for each, and `gone` for each it did not find.
 */
const ticketStates = (asked: readonly string[], found: readonly IssueState[]): TicketState[] =>
  asked.map(id => {
    const bead = found.find(one => one.id === id)
    return bead === undefined
      ? { id, title: null, status: GONE, isOpen: false }
      : { ...bead, isOpen: TRACKER.isOpen(bead.status) }
  })

/**
 * Asks the tracker about every tracked bead of the project and writes what
 * it says. Null when the beads are now fresh, or none is tracked; else why
 * their cached statuses may be stale.
 */
async function refreshTracked($: EngineInterface, project: string): Promise<string | null> {
  try {
    const run = runner($)
    const ids = await store.trackedTickets(run, project, TRACKER.name)
    if (ids.length === 0) return null
    const answer = await statesOf($, project, ids)
    if ('failure' in answer) return answer.failure
    await store.refreshTickets(run, project, TRACKER.name, ticketStates(ids, answer.states), now())
    return null
  } catch (error) {
    await fail($, 'refreshing beads', error)
    return error instanceof Error ? error.message : String(error)
  }
}

/**
 * Runs one command the person configured, filled in for a ticket, or says
 * why it was not run. `isUnanswered` marks a command that could not start or
 * outlasted its limit, which the tracker's next ticket would meet too.
 */
async function askTracker(
  $: EngineInterface,
  argv: readonly string[],
  ticket: TicketItem,
  links: readonly string[],
): Promise<{ ran: CommandResult } | { failure: string; isUnanswered: boolean }> {
  const filled = commandFor(argv, ticket, links)
  if ('failure' in filled) return { failure: filled.failure, isUnanswered: false }
  if (homeFolder === null) return { failure: 'there is no home folder to run it in', isUnanswered: true }
  try {
    return { ran: await commands($)(filled.argv, homeFolder) }
  } catch (error) {
    return { failure: plainReason(runFailure(filled.argv[0] ?? 'the command', error)), isUnanswered: true }
  }
}

/**
 * Asks a tracker about one ticket and writes what it says; a failure is
 * written as a check alone and its reason logged, which the row shows by the
 * day beside its status. Returns whether to go on to the tracker's next one.
 */
async function checkTicket($: EngineInterface, ticket: TicketItem, configured: TrackerCommands): Promise<boolean> {
  if (configured.status === null) return false
  const asked = await askTracker($, configured.status.run, ticket, configured.links)
  const answer = 'ran' in asked ? readStatus(asked.ran, configured.status, ticket.id) : asked
  try {
    if ('failure' in answer) {
      $.ui.log(`ledger-pane: checking ${itemName(ticket)}: ${answer.failure}`, { to: 'debug' })
      await store.markChecked(runner($), [ticket], now())
    } else {
      await store.refreshTickets(runner($), ticket.project, ticket.tracker, [answer], now())
    }
  } catch (error) {
    await fail($, 'refreshing tickets', error)
    return false
  }
  await reload($)

  return !('isUnanswered' in asked && asked.isUnanswered)
}

/**
 * Notes tickets as checked though their tracker was not asked about them,
 * having just failed to answer for another. Left as they were, they would
 * have the next refresh wait on it over again.
 */
async function passOver($: EngineInterface, tickets: TicketItem[]): Promise<void> {
  if (tickets.length === 0) return
  try {
    await store.markChecked(runner($), tickets, now())
  } catch (error) {
    await fail($, 'refreshing tickets', error)
  }
  await reload($)
}

/**
 * Asks the trackers the person configured about the project's tickets, a few
 * at a time. One whose command does not answer is asked nothing more, so it
 * costs a refresh one limit and not one per ticket.
 */
async function refreshConfigured($: EngineInterface, project: string): Promise<void> {
  try {
    const settings = await loadSettings($)
    let waiting = ticketsToCheck(await read($, itemsAtom), project, settings, now())
    const work = async (): Promise<void> => {
      for (let ticket = waiting.shift(); ticket !== undefined; ticket = waiting.shift()) {
        const { tracker } = ticket
        const configured = settings.trackers.get(tracker)
        if (configured === undefined || (await checkTicket($, ticket, configured))) continue
        const left = waiting.filter(one => one.tracker === tracker)
        waiting = waiting.filter(one => one.tracker !== tracker)
        await passOver($, left)
      }
    }
    await Promise.all(Array.from({ length: CHECKS_AT_ONCE }, work))
  } catch (error) {
    await fail($, 'refreshing tickets', error)
  }
}

/**
 * Runs a refresh of `project`, or waits for the one of its kind under way
 * there, so no command runs twice over.
 */
async function oncePerProject<T>(underway: Map<string, Promise<T>>, project: string, refresh: () => Promise<T>): Promise<T> {
  for (let other = underway.get(project); other !== undefined; other = underway.get(project)) {
    try {
      return await other
    } catch {
      // The call that began it was cut short, which says nothing of this one.
    }
  }
  // Taken off before it settles, so one that waited never finds it here again.
  const begun = refresh().finally(() => underway.delete(project))
  underway.set(project, begun)

  return begun
}

/**
 * Refreshes the project's beads and reads the ledger again. Returns why
 * their statuses may be stale, as {@link refreshTracked} does.
 */
function refreshBeads($: EngineInterface, project: string): Promise<string | null> {
  return oncePerProject(beadRefreshes, project, async () => {
    const staleBecause = await refreshTracked($, project)
    await reload($)
    return staleBecause
  })
}

/**
 * Refreshes the project's tickets, from bd and the configured trackers at
 * once, and reads the ledger again as answers arrive. Returns what
 * {@link refreshBeads} does. A tracker's failure or the database's never
 * rejects it; only the plugin being unloaded meanwhile does, when there is no
 * state left to write to.
 */
async function refreshAll($: EngineInterface, project: string): Promise<string | null> {
  const [staleBecause] = await Promise.all([
    refreshBeads($, project),
    oncePerProject(configuredRefreshes, project, () => refreshConfigured($, project)),
  ])

  return staleBecause
}

/** A bead as the tracker itself just reported it, ready to track. */
const checkedBead = (bead: IssueState): Omit<store.NewTicket, 'url' | 'source'> => ({
  ...bead,
  tracker: TRACKER.name,
  isOpen: TRACKER.isOpen(bead.status),
  isChecked: true,
})

/** Tracks a bead in the ledger session `where`, as the tracker itself just reported it. */
async function trackBead(run: Runner, where: SessionKey, bead: IssueState): Promise<void> {
  await store.trackTicket(run, where, { ...checkedBead(bead), url: null, source: 'shell' }, 'tracker', sessionId, now())
}

/**
 * Records what a shell command's tracker calls did: each bead it created
 * is tracked in this session's ledger session, and each tracked bead its
 * output names is refreshed. IDs come from the output, never the command,
 * since `bd` accepts a prefix of one.
 */
async function captureShell($: EngineInterface, isCreating: boolean, stdout: string): Promise<void> {
  const current = await ensureCurrent($)
  if (current === null) return
  const { project } = current
  const run = runner($)
  const prefix = await prefixOf($, project)
  const created = isCreating ? TRACKER.createdIds(stdout, prefix) : []
  const tracked = await store.trackedTickets(run, project, TRACKER.name)
  const mentioned = prefix === null ? [] : TRACKER.mentionedIds(stdout, prefix).filter(id => tracked.includes(id))
  const asked = [...new Set([...created, ...mentioned])]
  if (asked.length === 0) return
  const answer = await statesOf($, project, asked)
  if ('failure' in answer) return
  const shown = answer.states
  for (const id of created) {
    const bead = shown.find(one => one.id === id)
    if (bead !== undefined) await trackBead(run, current, bead)
  }
  await store.refreshTickets(run, project, TRACKER.name, ticketStates(mentioned, shown), now())
  await reload($)
}

/**
 * Whether an IDE runs this chat through the `claude-agent-acp` adapter, as
 * Zed does. A person is at it, though Claude Code starts it as it would a
 * script's session. Known by two variables the adapter's chats have, which a
 * `claude -p` run from the chat's own shell inherits: a third says it is such a
 * run. None is documented, and without the first two the chat is taken for a
 * script's.
 */
async function isAdapterChat($: EngineInterface): Promise<boolean> {
  return (
    (await $.env.get('CLAUDE_CODE_ENTRYPOINT')) === 'sdk-ts' &&
    (await $.env.get('CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS')) === '1' &&
    (await $.env.get('CLAUDE_CODE_CHILD_SESSION')) === undefined
  )
}

/**
 * Whether Claude Code runs this session in the background, as `claude --bg`
 * starts one. It calls such a session interactive, but nobody need be looking,
 * and a question would hold up its work until somebody does. Known by a
 * variable that Claude Code sets there: without it the session is asked as a chat is.
 */
const isInBackground = async ($: EngineInterface): Promise<boolean> => ((await $.env.get('CLAUDE_JOB_DIR')) ?? '') !== ''

/**
 * Which process of Claude Code this is; null where it does not say. Asked for as
 * a hook's command is told it: the plain variable names the process that started this
 * one. An older Claude Code may not have the call, and it is refused where the plugin's
 * data folder cannot be made; the ledger starts all the same.
 */
async function processOf($: EngineInterface): Promise<string | null> {
  try {
    return (await $.process.hookEnv()).CLAUDE_PID || null
  } catch {
    return null
  }
}

/**
 * Whether nobody is known to use this chat: it works in the background, and the
 * person has not come to it. Its first prompt does not show that they did, as
 * Claude Code gives what `claude --bg` was started with the origin of typed text.
 */
const isUnattended = (): boolean => isBackground && !hasCome

/**
 * Whether a prompt came from the phone or from Slack, which only the person writes
 * there. Neither need show as attached to the chat.
 */
const isFromAfar = (origin: PromptOrigin | undefined): boolean => origin?.kind === 'bridge' || origin?.kind === 'slack-ping'

/**
 * Whether the person wrote a prompt themselves. By its origin alone the task that
 * a worker is started with would be theirs, and so would what a script or an agent
 * starts `claude -p` with, and an answer in it an approval that nobody gave. So
 * somebody has to be at the chat, or the prompt itself has to come from afar. What
 * they do in the prompt box of a chat in the background is noted first, and whoever
 * writes from afar is noted before this is asked.
 */
const isPersons = (origin: PromptOrigin | undefined): boolean => isFromPerson(origin) && !isUnattended() && (isInteractive || isFromAfar(origin))

/**
 * Notes that the person has come to this chat. The first time a chat in the
 * background says so in its sign at once, and again once it goes on under a new
 * ID: loaded again before the next look, the plugin would take it for one that
 * nobody uses.
 */
function noteCome($: EngineInterface): void {
  const isSaid = signed !== null && signed.id !== leftChat
  if (hasCome && isSaid) return
  hasCome = true
  sayCome($)
}

/**
 * Has a chat in the background say in its sign that the person came. Not waited
 * for, and it never fails, as it hangs on what the person does. While Claude Code
 * still gives the ID of the chat that was left, that one's sign is not written again.
 */
function sayCome($: EngineInterface): void {
  if (!isBackground || dbPath === null) return
  const say = async (): Promise<void> => {
    if (leftChat === null || (await $.session.id()) !== leftChat) await renewSign($)
  }
  void say().catch((error: unknown) => $.ui.log(`ledger-pane: saying that the person came: ${String(error)}`, { to: 'debug' }))
}

/**
 * Acts on the person's answer to the topic question: the ledger session is
 * filed under the topic named, made when the project has none of that
 * name; null leaves it in Unsorted. An archived topic is not attached to.
 */
async function answerTopic($: EngineInterface, current: SessionKey, name: string | null): Promise<void> {
  const run = runner($)
  await store.markTopicAsked(run, current, now())
  if (name === null) return
  const existing = (await read($, topicsAtom)).find(
    topic => topic.project === current.project && topic.name.toLowerCase() === name.toLowerCase(),
  )
  if (existing !== undefined && existing.archivedAt !== null) {
    $.ui.toast(`Topic "${existing.name}" is archived; unarchive it in /ledger to attach this session.`)
    return
  }
  const topic = await store.findOrCreateTopic(run, current.project, name, sessionId, now())
  await store.attachSession(run, current, topic.id, sessionId, now())
}

/**
 * Records each question the dialog put: resolved with the person's answer,
 * or open when they left it unanswered. Claude saw the answers, so these
 * are not told back to it. The topic question is acted on, not recorded.
 *
 * What they wrote in place of picking is kept with an open one, for Claude to
 * judge. It has read the words but knows neither the decision's ID nor that it is
 * open, so it is asked to settle it as the turn ends ({@link remind}).
 */
async function captureQuestions(
  $: EngineInterface,
  questions: readonly { question: string; header?: string; options?: readonly { label: string }[] }[],
  dialog: DialogResult | undefined,
  isIdleTimeout: boolean,
): Promise<void> {
  const current = await ensureCurrent($)
  if (current === null) return
  const named = topicAnswer(questions, dialog?.answers, isIdleTimeout)
  if (named !== undefined) await answerTopic($, current, named)
  const run = runner($)
  for (const asked of askedQuestions(questions, dialog?.answers, dialog?.response)) {
    const id = await store.openDecision(
      run,
      {
        project: current.project,
        ledgerSession: current.session,
        title: asked.title,
        options: asked.options,
        // Closed by itself while they were away, it was answered by nobody.
        source: isIdleTimeout ? 'timeout' : 'question',
        sessionId,
        status: asked.answer === null ? 'open' : 'resolved',
        resolution: asked.answer,
        said: asked.said,
      },
      'agent',
      now(),
    )
    // Not of words that a dialog running out of time gave: the person may not have been done.
    if (asked.said === null || isIdleTimeout) continue
    const answered: AsRead = { project: current.project, tracker: '', id, raiser: sessionId, editedAt: null }
    toSettle = { decisions: [...(toSettle?.decisions ?? []), answered], isTurnOver: false }
  }
  await reload($)
}

/**
 * The project an `edit`, `resolve` or `drop` acts in: the session's own, `here`,
 * when the call names none, else the ledger project `given` names, read
 * from the ledger as it stands so a project first seen by another session
 * since this one last read is found. Where it cannot be read in time, one that
 * was known before by its whole path is taken, and of any other it is said that
 * it is not known.
 */
async function projectOf(
  $: EngineInterface,
  given: string | null,
  here: string,
  late: Promise<false>,
): Promise<{ root: string } | { refusal: string }> {
  if (given === null) return { root: here }
  const isRead = await readBeside($, late)
  const roots = [...new Set((await read($, sessionsAtom)).map(session => session.project))]
  if (isRead || roots.includes(given)) return projectNamed(given, roots)

  return { refusal: `The ledger could not be read just now, so it is not known whether it has the project ${given}. Nothing was changed; try it again.` }
}

/**
 * Reads the ledger again beside what Claude asked for, and says whether it could
 * in time: `late` is false once it is too late for all of it. What was written is
 * written, so Claude is told so, also where this never ends.
 */
const readBeside = async ($: EngineInterface, late: Promise<false>): Promise<boolean> =>
  within($, Promise.race([reload($), late]), false, LONGEST_READ_MS)

/** Serves one call of the `record_decision` tool: its answer, or a refusal. `isByAgent` where an agent within the chat made it. */
async function serveTool(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
  isByAgent: boolean,
): Promise<{ result: string } | { deny: string }> {
  const late = within($, new Promise<never>(() => undefined), false as const, LAST_READ_MS)
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The decision ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const request = toolRequest(input)
  if ('refusal' in request) return { deny: request.refusal }
  const run = runner($)
  try {
    switch (request.action) {
      case 'open': {
        const id = await store.openDecision(
          run,
          {
            project: current.project,
            ledgerSession: current.session,
            title: request.title,
            options: request.options,
            source: 'tool',
            sessionId,
            status: 'open',
            resolution: null,
          },
          'agent',
          now(),
        )
        // Claude is only asked to send it here, and goes on. Before the ledger is read again, which may take long.
        recorded.set(id, { title: request.title, chat: sessionId })
        untold.set(id, null)
        failedTries = 0
        noteStep($, [id], RECORDED)
        keepTelling($)
        // An agent may not have the tool that sends one.
        const isOff = isByAgent ? null : within($, Promise.race([areNotificationsOff($).catch(() => null), late.then(() => null)]), null, LONGEST_READ_MS)
        const isRead = await readBeside($, late)
        // The decision is recorded, whatever becomes of this.
        const asking = await askToTell($, await isOff, isRead).catch((error: unknown) => {
          $.ui.log(`ledger-pane: asking Claude for a notification: ${String(error)}`, { to: 'debug' })
          return ''
        })

        return { result: `Opened ${id}. Resolve it with this id once the person answers.${asking}` }
      }
      case 'edit': {
        const project = await projectOf($, request.project, current.project, late)
        if ('refusal' in project) return { deny: project.refusal }
        const key = { project: project.root, tracker: '', id: request.id }
        const outcome = await store.editDecision(run, key, { title: request.title, options: request.options }, sessionId, now())
        await readBeside($, late)
        const where = project.root === current.project ? 'this project' : projectName(project.root)
        switch (outcome) {
          case 'edited':
            return { result: `Edited ${request.id}; it keeps its id.` }
          case 'unchanged':
            return { deny: `That edit leaves ${request.id} as it is.` }
          case 'settled':
            return { deny: `${request.id} is settled; only an open decision can be edited. ${HOW_TO_REOPEN}` }
          case 'missing':
            return { deny: `No decision ${request.id} in ${where}.` }
        }
      }
      case 'resolve':
      case 'drop': {
        const settlement: store.Settlement =
          request.action === 'resolve'
            ? { status: 'resolved', resolution: request.resolution }
            : { status: 'dropped', resolution: request.reason }
        const project = await projectOf($, request.project, current.project, late)
        if ('refusal' in project) return { deny: project.refusal }
        const key = { project: project.root, tracker: '', id: request.id }
        const outcome = await store.settleDecision(run, key, settlement, 'agent', sessionId, now())
        await readBeside($, late)
        const where = project.root === current.project ? 'this project' : projectName(project.root)
        switch (outcome.kind) {
          case 'settled':
            return { result: `${settlement.status === 'resolved' ? 'Resolved' : 'Dropped'} ${request.id}.` }
          case 'already':
            return { deny: `${plainText(settledText(request.id, outcome))} ${HOW_TO_REOPEN}` }
          case 'missing':
            return { deny: `No decision ${request.id} in ${where}.` }
        }
      }
    }
  } catch (error) {
    await fail($, 'recording a decision', error)
    return { deny: `The decision ledger could not record that: ${error instanceof Error ? error.message : String(error)}` }
  }
}

/** What recording a ticket came to: what Claude is told, and whether it was new to the ledger. */
type Recorded = { result: string; isNew: boolean } | { deny: string }

/**
 * Where a ticket just recorded is, for Claude to tell a person who asked for it
 * to be put in a topic; null for one that was in this session already, of
 * which nothing is new.
 */
async function whereTicketIs($: EngineInterface, current: SessionKey, key: ItemKey, isNew: boolean): Promise<string | null> {
  const { items, sessions, topics } = await ledgerOf($)
  const held = isNew ? current.session : items.find(item => isSameItem(item, key))?.ledgerSession
  if (held === undefined || (!isNew && held === current.session)) return null
  const session = sessions.find(one => one.project === key.project && one.id === held)
  const topic = topics.find(one => one.project === key.project && one.id === session?.topic)
  const place = topic === undefined ? 'in no topic' : `in the topic ${JSON.stringify(plainLine(topic.name))}`
  if (!isNew) return `It is in the ledger session ${held} ${JSON.stringify(session?.name ?? '')}, ${place}; the person can move it from the pane.`

  return `It is in this session, ${place}${topic === undefined ? '; the person can put the session in one from the pane' : ''}.`
}

/** Whether the ledger, as it stands in the database, tracks the ticket; throws when it cannot be read. */
async function isTracked($: EngineInterface, key: ItemKey): Promise<boolean> {
  if (!(await reload($))) throw new store.LedgerDbError((await read($, readErrorAtom)) ?? 'the database did not answer')

  return (await read($, itemsAtom)).some(item => isSameItem(item, key))
}

/**
 * Records a bead Claude names, such as one another session created: its
 * title and status are what the tracker says, whatever Claude gave, and
 * only the link is kept from the call. One the tracker does not find, or
 * does not answer for, is refused.
 */
async function recordBead(
  $: EngineInterface,
  current: SessionKey,
  request: TicketRequest,
): Promise<Recorded> {
  const run = runner($)
  const key = { project: current.project, tracker: request.tracker, id: request.id }
  const answer = await statesOf($, current.project, [request.id])
  if ('failure' in answer) return { deny: `${TRACKER.name} did not answer: ${answer.failure}.` }
  const found = answer.states
  const bead = found.find(one => one.id === request.id)
  if (bead === undefined) return { deny: `${TRACKER.name} has no bead ${request.id}.` }
  const ticket = { ...checkedBead(bead), url: request.url, source: 'tool' } as const
  // Another session may have tracked it since the look: then it is updated, as one already there is.
  if (!(await isTracked($, key)) && (await store.trackTicket(run, current, ticket, 'agent', sessionId, now()))) {
    return { result: `Tracking ${itemName(key)}.`, isNew: true }
  }
  await store.refreshTickets(run, current.project, TRACKER.name, ticketStates([request.id], found), now())
  if (request.url !== null) await store.updateTicket(run, key, { url: request.url }, 'agent', sessionId, now())

  return { result: `Updated ${itemName(key)}.`, isNew: false }
}

/**
 * Records a ticket of a tracker other than bd, on Claude's word:
 * the fields given change one already tracked, and one that is not is
 * tracked in this session's ledger session.
 */
async function recordReported(
  $: EngineInterface,
  current: SessionKey,
  request: TicketRequest,
): Promise<Recorded> {
  const run = runner($)
  const { tracker, id, title, url, status, isOpen } = request
  const key = { project: current.project, tracker, id }
  const change: store.TicketChange = {
    ...(title === null ? {} : { title }),
    ...(url === null ? {} : { url }),
    ...(status === null ? {} : { status }),
    ...(isOpen === null ? {} : { isOpen }),
  }
  if (Object.keys(change).length === 0) {
    if (await isTracked($, key)) return { deny: 'Nothing to update: give a title, url, status or is_open.' }
  } else if (await store.updateTicket(run, key, change, 'agent', sessionId, now())) {
    return { result: `Updated ${itemName(key)}.`, isNew: false }
  }
  if (title === null) return { deny: `title is needed: ${itemName(key)} is not tracked yet.` }
  const ticket = { tracker, id, title, status: status ?? '', isOpen: isOpen ?? true, isChecked: false, url, source: 'tool' } as const
  if (await store.trackTicket(run, current, ticket, 'agent', sessionId, now())) return { result: `Tracking ${itemName(key)}.`, isNew: true }
  // Another session tracked it since the update found nothing: what was given changes that one.
  if (await store.updateTicket(run, key, change, 'agent', sessionId, now())) return { result: `Updated ${itemName(key)}.`, isNew: false }
  throw new store.LedgerDbError(`${itemName(key)} was not written`)
}

/** Serves one call of the `record_ticket` tool: its answer, or a refusal. */
async function serveTicket(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const request = ticketRequest(input)
  if ('refusal' in request) return { deny: request.refusal }
  try {
    const answer = isBead(request) ? await recordBead($, current, request) : await recordReported($, current, request)
    if ('deny' in answer) return answer
    const { result, isNew } = answer
    if (!(await reload($))) return { result }
    const where = await whereTicketIs($, current, { project: current.project, tracker: request.tracker, id: request.id }, isNew)
    return { result: where === null ? result : `${result} ${where}` }
  } catch (error) {
    await fail($, 'recording a ticket', error)
    return { deny: `The ledger could not record that: ${error instanceof Error ? error.message : String(error)}` }
  }
}

/** Serves one call of the `answer_question` tool: its answer, or a refusal. */
async function serveAnswer(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const request = answerRequest(input)
  if ('refusal' in request) return { deny: request.refusal }
  const { id, said, bead } = request
  if (isUnattended()) {
    await waitAgain($, current.project, id).catch((error: unknown) => $.ui.log(`ledger-pane: having a question wait again: ${String(error)}`, { to: 'debug' }))
    return { deny: refusedAnswer(id) }
  }
  const key = { project: current.project, id }
  const run = runner($)
  try {
    const words: string[] = []
    if (said !== null) {
      const told = replyWords(id, await store.answerQuestion(run, key, said, sessionId, now()), said.isAsking)
      if ('deny' in told) return told
      words.push(told.result)
    }
    if (bead !== null) {
      // Before the question names it, so that it never names one that is not there.
      const recorded = await recordBead($, current, { tracker: TRACKER.name, id: bead, title: null, url: null, status: null, isOpen: null })
      if ('deny' in recorded) return { deny: [...words, recorded.deny].join(' ') }
      const isNoted = await store.giveQuestionBead(run, key, bead)
      words.push(isNoted ? `${id} shows the bead ${bead}.` : `${id} has a bead already, or is not there: ${bead} was not noted on it.`)
    }
    await reload($)
    return { result: words.join(' ') }
  } catch (error) {
    await fail($, 'answering a question', error)
    return { deny: `The ledger could not record that: ${error instanceof Error ? error.message : String(error)}` }
  }
}

/**
 * Has a question wait again whose answer was refused, where it counts as told to
 * this chat, or to one that went on as it: else it would not be given to it once
 * the person comes. One told to another chat is that one's. Where that cannot be
 * found out, it is noted as lost, which counts only for what this chat was told.
 */
async function waitAgain($: EngineInterface, project: string, id: string): Promise<void> {
  try {
    if (!(await reload($))) throw new Error('the ledger could not be read')
    const { questions } = await ledgerOf($)
    const toldTo = questions.find(one => one.project === project && one.id === id && one.waits && one.isTold)?.toldTo ?? null
    if (toldTo === null || (await ownAmong($, sessionId, [toldTo])).length === 0) return
    await putBackAsked($, project, [id], toldTo)
  } catch (error) {
    lost.add(id)
    throw error
  }
}

/** What Claude is told when a decision it would change is settled. */
const HOW_TO_REOPEN = 'Only the person can reopen it, with o in the pane.'

/** For whom a question waits that this chat looks up, in words for Claude; null where it is for this chat. */
async function waitsForOther($: EngineInterface, ledger: Ledger, current: SessionKey, question: Question): Promise<string | null> {
  const [at, id] = [await $.clock.now(), await $.session.id()]
  const { project } = current
  const me = { ...ownSign(id, project, at), topic: topicAt(ledger, { tier: 'session', ...current }), used: usedAt ?? at }
  const names = new Map(ledger.topics.filter(one => one.project === project).map(one => [one.id, one.name]))

  return waitsFor(question, me, await otherChats($, id, at), names)
}

/**
 * Serves one call of the `query_ledger` tool: its answer, or a refusal.
 * It is answered from the ledger as it stands, so a refusal never waits
 * for a tracker. A list that may hold tickets is then answered again once
 * they are refreshed, since they change outside this session; when that
 * fails the answer comes from the cache and says so, for beads in a line of
 * its own and for others by the day beside the status. A list of beads
 * alone waits for bd alone.
 */
async function serveQuery(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const query = queryRequest(input)
  if ('refusal' in query) return { deny: query.refusal }
  const unread = async () => ({ deny: `The ledger could not be read: ${(await read($, readErrorAtom)) ?? 'the database did not answer'}.` })
  if (!(await reload($))) return unread()
  const ledger = await ledgerOf($)
  const { project } = current
  const looked = 'id' in query ? ledger.questions.find(one => one.project === project && one.id === query.id && one.waits) : undefined
  const whose = looked === undefined ? null : await waitsForOther($, ledger, current, looked)
  let answer = 'id' in query ? lookupAnswer(ledger, current, query.id, liveTrackers, whose) : queryAnswer(ledger, current, query, null, liveTrackers, isUnattended())
  if (!('id' in query) && query.kind !== 'decision' && query.kind !== 'question' && !('refusal' in answer)) {
    const staleBecause = await (query.kind === 'bead' ? refreshBeads($, current.project) : refreshAll($, current.project))
    if (!(await reload($))) return unread()
    answer = queryAnswer(await ledgerOf($), current, query, staleBecause, liveTrackers, isUnattended())
  }

  if ('refusal' in answer) return { deny: answer.refusal }
  // Read whole by the chat it is for, it has been told, and what is answered
  // is this. Read by another, it still waits for that one.
  if (looked !== undefined && whose === null) {
    try {
      await store.tellQuestions(runner($), project, [looked], sessionId)
      lost.delete(looked.id)
    } catch (error) {
      // It is only told once more.
      $.ui.log(`ledger-pane: noting that a question was read: ${String(error)}`, { to: 'debug' })
    }
  }

  return { result: answer.text }
}

/**
 * The context for the person's next prompt: their pane changes since the
 * last one, and, for an interactive session whose ledger session has no
 * topic and has not been asked, the instruction to put the topic question,
 * sent once. The first prompt is also kept, whole, as the ledger
 * session's opening prompt.
 */
async function promptContext($: EngineInterface, prompt: string): Promise<string[]> {
  const current = await ensureCurrent($)
  if (current === null) return []
  const run = runner($)
  const context: string[] = []
  const notes = noteText(await store.takeNotes(run, sessionId))
  if (notes !== null) context.push(plainText(notes))
  const own = async () => (await read($, sessionsAtom)).find(one => one.project === current.project && one.id === current.session)
  // A session linked since the last read (after a `/clear`) is read in first.
  const session = (await own()) ?? (await reload($), await own())
  if (session !== undefined && session.firstPrompt === null) await store.keepFirstPrompt(run, current, prompt, now())
  if (isInteractive && session !== undefined && session.topic === null && session.topicAskedAt === null && !(await isInBackground($))) {
    const ledger = await ledgerOf($)
    context.push(topicInstruction(recentTopics(ledger, current.project).map(topic => topic.name)))
    await store.markTopicAsked(run, current, now())
  }
  await reload($)

  return context
}

/**
 * A prompt the person sent that opens as a pane answer does is a reply they
 * drafted from `Something else…`: it is recorded as their answer to that
 * decision, which stays open for Claude to settle. Only for a prompt that they
 * wrote ({@link isPersons}): an answer that the pane sent itself was recorded
 * when it was sent.
 */
async function recordDraftedReply($: EngineInterface, prompt: string): Promise<void> {
  const reply = draftedReply(prompt, await read($, itemsAtom))
  if (reply === null) return
  await store.logAnswer(runner($), reply.key, { kind: 'reply', text: reply.text }, sessionId, now())
  await reload($)
}

/**
 * Records what the person answered by typing `D-7KQ2: 1`, as `/ledger decisions`
 * tells them to, and gives what Claude is to know of it: which option a number
 * is. One that was reworded since they were shown it is not recorded; nor is a
 * number for one that was ever reworded, where this process did not list it and
 * so cannot know which options they saw. What Claude showed them is not known here
 * either, so it judges by the chat. Only for a prompt that the person wrote
 * ({@link isPersons}). Null where there is nothing to say.
 */
async function takeTypedAnswers($: EngineInterface, prompt: string, wasWorking: boolean): Promise<string | null> {
  const project = link?.key.project
  if (project === undefined) return null
  const typed = typedAnswers(prompt, await read($, itemsAtom), project)
  if (typed.length === 0) return null
  const isChanged = ({ item, said }: Typed): boolean =>
    listed.has(item.id) ? listed.get(item.id) !== item.editedAt : isByNumber(said) && item.editedAt !== null
  const taken: (Typed & { taken: Taken })[] = []
  for (const one of typed) {
    const { project, tracker, id, editedAt } = one.item
    if (isChanged(one)) {
      taken.push({ ...one, taken: 'reworded' })
      continue
    }
    try {
      const isIn = await store.logAnswer(runner($), { project, tracker, id }, one.said, sessionId, now(), { editedAt })
      taken.push({ ...one, taken: isIn ? 'recorded' : 'refused' })
    } catch (error) {
      await fail($, 'recording an answer to a decision', error)
      taken.push({ ...one, taken: 'failed' })
    }
  }
  await reload($)

  return typedNote(taken, wasWorking)
}

/** /ledger decisions: the open ones as text, for the person alone. */
async function listDecisions($: EngineInterface, asked: Asked): Promise<string> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) return `The ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.`
  if (!(await reload($))) return `The ledger could not be read: ${(await read($, readErrorAtom)) ?? 'the database did not answer'}.`
  const ledger = await ledgerOf($)
  const { text, shown } = decisionsText(ledger, current, asked)
  // Whoever reads them here need not be told of them.
  for (const item of shown) {
    listed.set(item.id, item.editedAt)
  }
  callOff($, shown.map(({ id }) => id), 'you had it printed')

  return text
}

/** A ticket's expanded text. A failure's reason comes first, in the line the pane colors, then what the ledger holds. */
const ticketText = (item: TicketItem, detail: Detail): string => {
  switch (detail.shows) {
    case 'ledger':
      return ticketDetail(item)
    case 'asking':
      return `Asking ${item.tracker}…`
    case 'answer':
      return detail.text
    case 'failure':
      return isBead(item) ? `${detail.reason}\nCached: ${item.title} [${item.status}]` : `${detail.reason}\n${ticketDetail(item)}`
  }
}

/** The tier the pane shows: the one navigated to, else the session's home. */
async function shownPath($: EngineInterface): Promise<TierPath> {
  return (await read($, pathAtom)) ?? homePath(await ledgerOf($), await read($, currentAtom))
}

/** Closes every prompt the pane may have open: a resolution, a reply, a name, a picker, a confirmation. */
async function closePrompts($: EngineInterface): Promise<void> {
  await update($, resolvingAtom, () => null)
  await update($, replyingAtom, () => null)
  await update($, promotingAtom, () => null)
  await update($, namingAtom, () => null)
  await update($, pickingAtom, () => null)
  await update($, mergingAtom, () => null)
  await update($, clearingAtom, () => null)
  await update($, clearingItemAtom, () => null)
  await update($, takingBackAtom, () => null)
  await update($, askingAtom, () => null)
  await update($, beadingAtom, () => null)
  await holdBack($)
}

/** Shows another tier, with nothing selected. */
async function navigate($: EngineInterface, path: TierPath): Promise<void> {
  await update($, pathAtom, () => path)
  await update($, selectedAtom, () => null)
  await update($, detailAtom, () => null)
  await update($, promptOpenAtom, () => false)
  await update($, openedAtom, () => null)
  await closePrompts($)
}

/** Selects a row, folding away another's detail and closing any prompt. */
async function select($: EngineInterface, key: RowKey): Promise<void> {
  await update($, selectedAtom, () => key)
  await update($, detailAtom, () => null)
  await update($, openedAtom, () => null)
  await closePrompts($)
}

/** The most lines that the field shows of a message that is edited, which may have more. */
const EDIT_ROWS = 8

/** The longest the ring waits for the pane to be drawn: it may not be at all. */
const DRAWN_WITHIN_MS = 500
/** From when the pane says what to draw until the terminal has drawn it, as a rule. */
const DRAWING_MS = 60
/** After that, even on a busy computer. */
const SURELY_DRAWN_MS = 250

/**
 * The focus ring is about to move onto an element of the pane: a row is
 * selected first, so the keys act on the row the ring is on. Were they apart,
 * a key pressed with the ring on an unselected row would find no button of
 * the pane's to press, and the pane would give up the keyboard.
 *
 * It returns once the pane is drawn so, whether the row was newly selected. The host keeps the ring's place by
 * number, and a row's keys are drawn above it: moved any sooner, the ring
 * would be left on one of them, and Enter would press that.
 */
async function focusRow($: EngineInterface, element: string | undefined): Promise<boolean> {
  if (element === undefined || !element.startsWith('{')) return false
  let key: RowKey
  try {
    key = JSON.parse(element) as RowKey
  } catch {
    return false
  }
  if (!['project', 'topic', 'session', 'item', 'question'].includes(key.row)) return false
  if (isSameRow(await read($, selectedAtom), key)) return false
  const drawn = new Promise<void>(tell => {
    awaitedRow = { key, tell }
  })
  await select($, key)
  await Promise.race([drawn, $.clock.sleep(DRAWN_WITHIN_MS)])
  await $.clock.sleep(DRAWING_MS)

  return true
}

/**
 * Puts the ring on `element` again, a row it has just moved onto, in case the
 * pane was drawn late and left it elsewhere. Not once it has moved since: the
 * person may be elsewhere by then, or typing in a field.
 */
function putBack($: EngineInterface, element: string): void {
  const move = ringMoves
  $.clock.after(SURELY_DRAWN_MS, async () => {
    if (move !== ringMoves) return
    // One that is gone by now, its tier left, is refused.
    await $.ui.focus({ requestId: PANE, key: element }).catch(() => undefined)
  })
}

/**
 * Has the ring move onto a text field that is about to be drawn. By itself a
 * field takes it only while the person has never moved it, and what they then
 * type would go to Claude's prompt.
 */
function focusField($: EngineInterface, key: 'resolution' | 'reply' | 'naming' | 'pick-new' | 'asking'): void {
  ringMoves += 1
  // The host waits for the field to be drawn, which is after this press ends.
  $.clock.after(0, async () => {
    await $.ui.focus({ requestId: PANE, key }).catch(() => undefined)
  })
}

/**
 * A row was pressed: one not yet selected (by a click) is selected; the
 * selected row, which the focus ring's row is, drills into the tier it
 * names or expands its item.
 */
async function press($: EngineInterface, key: RowKey): Promise<void> {
  if (!isSameRow(await read($, selectedAtom), key)) {
    await select($, key)
    return
  }
  const path = pathOf(key)
  if (path !== null) await navigate($, path)
  else if (key.row === 'item') await toggleDetail($, { project: key.project, tracker: key.tracker, id: key.id })
  else if (key.row === 'question') await toggleQuestion($, { project: key.project, id: key.id })
}

/**
 * What a ticket's content command prints, asked for with the settings as
 * they are now; null when its tracker has none. `onAsking` is called before
 * the command is run.
 */
async function configuredContent(
  $: EngineInterface,
  ticket: TicketItem,
  onAsking: () => Promise<void>,
): Promise<Content | { failure: string } | null> {
  const configured = (await loadSettings($)).trackers.get(ticket.tracker)
  if (configured === undefined || configured.content === null) return null
  await onAsking()
  const asked = await askTracker($, configured.content, ticket, configured.links)

  return 'ran' in asked ? readContent(asked.ran) : asked
}

/** What bd shows of a bead, or why it does not, as plain text. */
async function beadContent($: EngineInterface, bead: TicketItem): Promise<Content | { failure: string }> {
  const fetched = await TRACKER.detail(commands($), bead.project, bead.id)

  return 'text' in fetched ? plainContent(fetched.text, fetched.isCut === true) : { failure: plainReason(fetched.failure) }
}

/**
 * Expands an item's detail beneath its row, or collapses it when it is
 * expanded. A ticket's text is asked of its tracker on each expand, where
 * there is a command to ask with, and kept only while expanded; any other
 * detail is drawn from the ledger. The ticket itself is not changed.
 */
async function toggleDetail($: EngineInterface, key: ItemKey): Promise<void> {
  const shown = await read($, detailAtom)
  if (shown !== null && isSameItem(shown.key, key)) {
    await update($, detailAtom, () => null)
    return
  }
  const item = (await read($, itemsAtom)).find(one => isSameItem(one, key))
  if (item === undefined) return
  // An answer may come after the item was collapsed, or another expanded.
  const show = async (detail: Detail): Promise<void> => {
    await update($, detailAtom, open => (open === null || !isSameItem(open.key, key) ? open : detail))
  }
  await update($, detailAtom, (): Detail => ({ key, shows: isBead(item) ? 'asking' : 'ledger' }))
  if (item.kind !== 'ticket') return
  const fetched = isBead(item) ? await beadContent($, item) : await configuredContent($, item, () => show({ key, shows: 'asking' }))
  if (fetched === null) return
  await show('text' in fetched ? { key, shows: 'answer', ...fetched } : { key, shows: 'failure', reason: fetched.failure })
}

/** An open decision of the ledger as it stands, or undefined when it is gone or settled. */
async function openDecision($: EngineInterface, key: ItemKey): Promise<DecisionItem | undefined> {
  const item = (await read($, itemsAtom)).find(one => isSameItem(one, key))
  return item?.kind === 'decision' && item.status === 'open' ? item : undefined
}

/**
 * What came of writing what the person typed: done, refused since the decision
 * is no longer as they read it, or failed, which says nothing of the decision.
 */
type Written = 'done' | 'refused' | 'failed'

/** What the person is told of an answer that was held. */
const heldWords = ({ id }: ItemKey): string => `The answer to ${id} is held. It goes when you press b, or when nothing is left to answer.`

/** What they are told of one refused. */
const refusedWords = ({ id }: ItemKey): string => `${id} was settled or reworded since, so the answer was not saved. Look at it again.`

/**
 * Takes the person's answer to a decision: held while they answer in a batch
 * (§5.7), and else saved, for another agent to be given with its next call, or
 * waiting for this chat and sent with all else that waits, at once when the
 * chat is in no turn and else after it. Saved first, it is there still when
 * Claude Code will not take it, as after the person stopped Claude. The
 * decision stays open for whoever raised it to settle. Returns what came of
 * it, which the person is told.
 */
async function saveAnswer($: EngineInterface, decision: AsRead, answer: store.SentAnswer): Promise<Written> {
  const key: ItemKey = { project: decision.project, tracker: decision.tracker, id: decision.id }
  const isOthers = decision.raiser.startsWith(store.OTHER_AGENT)
  let given: store.GivenAnswer
  try {
    const receiver = isOthers ? decision.raiser : await $.session.id()
    given = await store.giveAnswer(runner($), key, answer, { receiver, isFromPane: true, now: now() }, { editedAt: decision.editedAt })
  } catch (error) {
    await fail($, 'recording the answer', error)
    await reload($)
    return 'failed'
  }
  if (given === 'held') $.ui.toast(heldWords(key))
  if (given === 'refused') $.ui.toast(refusedWords(key))
  if (given === 'saved' && isOthers) $.ui.toast('Saved. The agent sees it the next time it uses the ledger; send it a message if it is waiting.')
  if (given === 'saved' && !isOthers && isTurnRunning) $.ui.toast(`Saved. Claude gets ${key.id}'s answer once this turn has ended.`)
  await reload($)

  return given === 'refused' ? 'refused' : 'done'
}

/**
 * Has what waits for this chat sent now, when it may be: the person has acted
 * in the pane, so what could not be sent before is tried again, as an answer
 * to that act. Claude Code takes it as one only until the handler of the press
 * returns, so that has to wait for this; a set that the answer just held
 * completes goes here too.
 */
async function sendAtOnce($: EngineInterface): Promise<void> {
  isInteractive = true
  noteCome($)
  // A look may have begun before the press, and is soon over unless it waits for a turn to end.
  if (sending !== null) await Promise.race([sending, $.clock.sleep(SENT_WITHIN_MS)])
  isHeldBack = false
  sought = null
  if (dbPath === null) return
  const files = await ledgerFiles($, dbPath).catch(() => '')
  // Another press may have come first, and sends this answer too.
  if (sending === null) await beginSending($, files, 'Answered in the ledger pane')
}

/** Handles an act of the person's in the pane that may send an answer: no look sends anything meanwhile, since the act alone may be what lets it in. */
async function inPress(act: () => Promise<void>): Promise<void> {
  presses += 1
  try {
    await act()
  } finally {
    presses -= 1
  }
}

/** A decision as the pane shows it now, to hold an answer or a settlement to what the person read. */
const asRead = (item: DecisionItem): AsRead => ({
  project: item.project,
  tracker: item.tracker,
  id: item.id,
  raiser: item.sessionId,
  editedAt: item.editedAt,
})

/**
 * What the reply field holds, kept as it is typed: a refused reply is set as
 * the field's text, and drawing the old one again could undo what was typed
 * since. Not in `$.state`, which would draw the pane at every key.
 */
let typedReply = ''

/** What the resolution's field holds, kept for the same reason. */
let typedResolution = ''

/**
 * The reply typed to another agent's decision was entered; an empty one says
 * nothing. One not saved took writing, so its field stays with it, and once
 * refused is held to the decision's present wording. Saving takes a moment, in which
 * Enter may be pressed again, and the field canceled or opened for another
 * decision: only the reply being saved is closed or given back.
 */
async function submitReply($: EngineInterface, decision: AsRead, text: string): Promise<void> {
  const isEmpty = text.trim() === ''
  // Checked and marked in one step, or a second Enter would pass the check too.
  let isTaken = false
  await update($, replyingAtom, now => {
    isTaken = now !== null && !now.isSaving && isSameItem(now, decision)
    if (now === null || !isTaken) return now
    return isEmpty ? null : { ...now, isSaving: true }
  })
  if (!isTaken || isEmpty) return
  await inPress(async () => {
    await saveReply($, decision, text)
    if (!decision.raiser.startsWith(store.OTHER_AGENT)) await sendAtOnce($)
  })
}

/** Saves the reply `text`, and closes its field, or gives it back when it was not saved. */
async function saveReply($: EngineInterface, decision: AsRead, text: string): Promise<void> {
  const written = await saveAnswer($, decision, { kind: 'reply', text: text.trim() })
  const item = (await read($, itemsAtom)).find(one => isSameItem(one, decision))
  const isTold = written === 'refused' && item?.kind === 'decision' && item.status === 'open'
  const seen = isTold ? asRead(item) : decision
  await update($, replyingAtom, now => {
    if (now === null || !now.isSaving || !isSameItem(now, decision)) return now
    if (written === 'done') return null
    typedReply = text
    return { ...seen, draft: text, isSaving: false }
  })
}

/** An option row was pressed: the option is the person's answer. */
async function answerWith($: EngineInterface, key: ItemKey, option: string): Promise<void> {
  const item = await openDecision($, key)
  if (item === undefined) return
  await inPress(async () => {
    const written = await saveAnswer($, asRead(item), { kind: 'option', option })
    if (written === 'done' && !isRaisedElsewhere(item)) await sendAtOnce($)
  })
}

/**
 * b: has the person's answers held from now on, or sends all that are held and
 * holds no more. By what the pane showed when it was pressed: another window
 * may have been first, and then nothing is done twice.
 */
async function switchBatch($: EngineInterface, wasOn: boolean): Promise<void> {
  await inPress(() => turnBatch($, wasOn))
}

/** Turns the batch on, or off when it `wasOn`, and says so. */
async function turnBatch($: EngineInterface, wasOn: boolean): Promise<void> {
  try {
    if (wasOn) {
      const sent = await store.leaveBatch(runner($), now())
      $.ui.toast(sent === 0 ? 'The batch is off. Nothing was held.' : `The batch is off. ${sent === 1 ? 'One answer goes' : `${sent} answers go`} out.`)
    } else {
      await store.beginBatch(runner($))
      $.ui.toast('Your answers are held from now on. b sends them.')
    }
  } catch (error) {
    await fail($, wasOn ? 'sending the answers held' : 'beginning a batch', error)
    return
  }
  await reload($)
  if (wasOn) await sendAtOnce($)
}

/** w: takes back the answer held to the selected decision, or asks whether to take back all beneath the selected row. */
async function askTakeBack($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected === null) return
  if (selected.row === 'item') {
    await takeBack($, [{ project: selected.project, tracker: selected.tracker, id: selected.id }])
    return
  }
  const held = heldBeneath(await ledgerOf($), selected)
  if (held.length === 0) return
  await closePrompts($)
  await update($, takingBackAtom, () => held)
}

/** Takes back the answers held to `keys`, which are then never sent. */
async function takeBack($: EngineInterface, keys: readonly ItemKey[]): Promise<void> {
  await update($, takingBackAtom, () => null)
  try {
    const taken = await store.takeBack(runner($), keys)
    $.ui.toast(taken === 0 ? 'Nothing is held there any more.' : taken === 1 ? 'Took the answer back.' : `Took ${taken} answers back.`)
  } catch (error) {
    await fail($, 'taking answers back', error)
  }
  await reload($)
}

/** Changes the session `told` has not heard of, for an answer to end with. */
type Untold = Awaited<ReturnType<typeof store.readNotes>> & { told: string }

/** Reads what the session `told` has not heard of; nothing, saying why, when it cannot be read. */
async function changesToTell($: EngineInterface, told: string): Promise<Untold> {
  try {
    return { ...(await store.readNotes(runner($), told)), told }
  } catch (error) {
    await fail($, 'reading the changes to tell Claude', error)
    return { notes: [], read: [], told }
  }
}

/**
 * Sends Claude the person's `answers`, in their words, with the changes
 * `untold` after them, which are then marked told. Returns whether they
 * reached Claude; when not, the person is told why, and that they wait. Nothing
 * is waited for before they are submitted, and `enters` is called as soon as
 * they have gone in.
 */
async function submitAnswers($: EngineInterface, answers: readonly PlacedAnswer[], untold: Untold, enters: () => void, consent?: string): Promise<boolean> {
  const changes = noteText(untold.notes, true)
  const text = [answersText(answers), ...(changes === null ? [] : [plainText(changes)])].join('\n\n')
  try {
    const sent = await $.prompt.submit({ text, asUser: true, ...(consent === undefined ? {} : { consent }) })
    if (sent.drop !== undefined) {
      const waits = answers.length === 1 ? `${answers[0]?.item.id}'s answer waits, and goes` : `The ${answers.length} answers wait, and go`
      $.ui.toast(`Not sent: ${sent.drop.replace(/[\s.]+$/, '')}. ${waits} once Claude's next turn has ended.`)
      return false
    }
  } catch (error) {
    await fail($, 'sending what was answered to Claude', error)
    return false
  }
  // Before anything else is waited for: a turn may be a short one.
  isTurnAwaited = true
  const isAmong = (one: AsRead): boolean => answers.some(({ item }) => isSameItem(item, one))
  const left = toSettle?.isTurnOver === true ? toSettle.decisions.filter(one => !isAmong(one)) : []
  const decisions = [...left, ...(answers.length > 1 ? answers.map(({ item }) => asRead(item)) : [])]
  toSettle = decisions.length > 0 ? { decisions, isTurnOver: false } : null
  enters()
  try {
    if (untold.read.length > 0) await store.markTold(runner($), untold.told, untold.read)
  } catch (error) {
    await fail($, 'marking the changes told', error)
  }

  return true
}

/** Leaves the answers in hand waiting in the ledger again. Those that cannot be left so are kept in hand, for the next look. */
async function leaveWaiting($: EngineInterface): Promise<void> {
  if (inHand === null) return
  inHand.isLeft = true
  await store.returnAnswers(runner($), inHand.marks)
  inHand = null
}

/**
 * Sends Claude every answer that waits for this chat, in one prompt, unless
 * one may not be sent now: first those held for which this chat's turn was
 * waited for (§5.7) are let go to wait. `files` is what the
 * ledger's files are like: answers are sought once for each change of them, and
 * after each turn. All that takes time is done before the answers are taken,
 * since what is taken may no longer stand, or be this chat's, by the time a
 * prompt that had to wait goes in. `consent` names the act of the person's
 * that is being handled, if one is.
 */
async function sendWaiting($: EngineInterface, files: string, consent?: string): Promise<void> {
  if (inHand?.isLeft === true) await leaveWaiting($)
  if (!isInteractive) return
  const id = await $.session.id()
  await followPane($, id)
  if (isTurnRunning) return
  // A `/clear` leaves behind the turn that was waited for.
  if (seenTo !== null && seenTo !== id) isTurnAwaited = isHeldBack = false
  seenTo = id
  if (isTurnAwaited || isHeldBack || (sought?.id === id && sought.files === files)) return
  const run = runner($)
  const complete = await store.completeFor(run)
  const answered = new Set([...complete, ...(await store.awaitedChats(run))])
  // By this it is known too under which names a question may be written to it.
  const own = await ownAmong($, id, [...new Set([...answered, ...(await store.askedChats(run))])])
  const chats = own.filter(chat => answered.has(chat))
  const isStillIdle = async (): Promise<boolean> => !isTurnRunning && (await $.session.id()) === id
  if (chats.length > 0) {
    if (complete.some(chat => chats.includes(chat)) && (await isStillIdle())) await store.sendComplete(run, chats, now())
    if (!(await reload($))) return
    const untold = await changesToTell($, id)
    if (!(await isStillIdle())) return
    const taken = await store.takeAnswers(run, chats)
    if (taken.length > 0) {
      inHand = { marks: taken.map(({ mark }) => mark), isLeft: false }
      const { items, sessions, topics } = newestRead.ledger
      const answers = taken.flatMap(({ key, said }): PlacedAnswer[] => {
        const item = items.map(plainItem).find(one => isSameItem(one, key))
        if (item?.kind !== 'decision') return []
        return [{ item, place: answerPlace(item, sessions, topics), said: plainText(said.kind === 'option' ? said.option : said.text) }]
      })
      // Asked and answered since the read, or no longer the chat's to be told: the next look is in time.
      if (answers.length < taken.length || !(await isStillIdle())) {
        await leaveWaiting($)
        return
      }
      $.ui.toast(answers.length === 1 ? `Sending ${answers[0]?.item.id}'s answer to Claude.` : `Sending ${answers.length} answers to Claude.`)
      const enters = () => {
        inHand = null
      }
      if (!(await submitAnswers($, answers, untold, enters, consent))) {
        isHeldBack = true
        await leaveWaiting($)
      }
      sought = { id, files }
      return
    }
  }
  await remind($, isStillIdle)
  sought = { id, files }
}

/** Gives the chat `id`, that the pane is beside, what was given in the pane beside an earlier one and has not been sent. */
async function followPane($: EngineInterface, id: string): Promise<void> {
  for (const chat of clearedChats.filter(one => one !== id)) await store.readdress(runner($), chat, id)
  clearedChats = clearedChats.filter(one => one === id)
}

/**
 * Names to Claude, once, the decisions it was given several answers to, or
 * words of the person's in a dialog, and left open without a word of them in the
 * turn that has ended. One reworded since asks something else, and one the
 * person holds another answer to waits for that. The prompt is the plugin's, not the person's.
 * Should a turn have begun meanwhile, it may settle them: its end has them
 * looked at again.
 */
async function remind($: EngineInterface, isStillIdle: () => Promise<boolean>): Promise<void> {
  if (toSettle?.isTurnOver !== true || toSettle.decisions.length === 0 || !(await reload($)) || !(await isStillIdle())) return
  const { decisions } = toSettle
  toSettle = null
  const { items } = newestRead.ledger
  const left = decisions.flatMap(one => {
    const item = items.find(other => isSameItem(other, one))
    return item?.kind === 'decision' && item.status === 'open' && item.editedAt === one.editedAt && !isHeld(item) ? [item] : []
  })
  if (left.length === 0) return
  const sent = await $.prompt.submit({ text: reminderText(left, await read($, projectAtom)) })
  if (sent.drop === undefined) isTurnAwaited = true
}

/** Has what waits for this chat seen to, unless that is under way. Not waited for: a prompt goes in when a running turn ends. */
function seeToWaiting($: EngineInterface, files: string): void {
  if (sending === null && presses === 0) void beginSending($, files)
}

/** Sends what waits, with nothing else being sent until it is done. It never rejects. */
function beginSending($: EngineInterface, files: string, consent?: string): Promise<void> {
  sending = sendWaiting($, files, consent)
    .catch((error: unknown) => $.ui.log(`ledger-pane: sending what waits: ${String(error)}`, { to: 'debug' }))
    .finally(() => {
      sending = null
    })

  return sending
}

/**
 * `Something else…` was pressed: the answer's opening and question go in
 * the prompt box with the answer left empty, for the person to write their
 * own answer or start a conversation about the decision. Nothing is
 * recorded until they send it (the `prompt.submit` hook); a draft never
 * sent leaves nothing. A draft already in the box is kept, the reply put
 * after it.
 */
async function draftReply($: EngineInterface, key: ItemKey): Promise<void> {
  const item = await openDecision($, key)
  if (item === undefined) return
  // What is sent from the prompt box cannot be held.
  if (isRaisedElsewhere(item) || (await read($, batchAtom)).isOn) {
    await closePrompts($)
    await update($, replyingAtom, () => ({ ...asRead(item), draft: '', isSaving: false }))
    focusField($, 'reply')
    return
  }
  const text = answerText(item, answerPlace(item, await read($, sessionsAtom), await read($, topicsAtom)), null)
  const draft = await $.prompt.read()
  const filled = await $.prompt.fill(draft.text.trim() === '' ? { text } : { text: `\n${text}`, mode: 'append' })
  if (!filled.isFilled) {
    $.ui.toast(
      filled.refusal === 'dialog'
        ? 'Close the open dialog, then press Something else… again.'
        : 'There is no prompt box here to write a reply in.',
    )
  }
}

/** u: shows the tier above. */
async function goUp($: EngineInterface): Promise<void> {
  const parent = parentPath(await ledgerOf($), await shownPath($))
  if (parent !== null) await navigate($, parent)
}

/** The selected item, if an item row is selected and still in the list. */
async function selectedItem($: EngineInterface): Promise<Item | undefined> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'item') return undefined
  return (await read($, itemsAtom)).find(item => isSameItem(item, selected))
}

/**
 * Settles a decision on the person's behalf, to be told to Claude. The pane
 * may show as open one settled since it was read: that one is left as it is,
 * and a toast says how it was settled. So is one reworded since the person
 * read it, at `editedAt`, which alone counts as refused: with the others there
 * is nothing left to settle.
 */
async function settle(
  $: EngineInterface,
  item: DecisionItem,
  settlement: store.Settlement,
  editedAt: string | null,
): Promise<Written> {
  let written: Written = 'failed'
  try {
    const outcome = await store.settleDecision(runner($), item, settlement, 'person', toldTo(item, sessionId), now(), { editedAt })
    written = outcome.kind === 'reworded' ? 'refused' : 'done'
    if (outcome.kind === 'reworded') {
      $.ui.toast(`${item.id} was reworded since you read it, so nothing was changed. Look at it again.`)
    }
    if (outcome.kind === 'already') $.ui.toast(plainReason(settledText(item.id, outcome)))
    if (outcome.kind === 'missing') $.ui.toast(`${item.id} is no longer in the ledger.`)
  } catch (error) {
    await fail($, 'settling a decision', error)
  }
  await reload($)

  return written
}

/**
 * Whether the person may say a ticket's standing: that a settled one is open
 * again, always, since no tracker but bd is asked about a settled ticket; and
 * that an open one is done, only where none of the `live` trackers can be
 * asked about it, whose word would otherwise undo theirs. Never of a bead.
 */
const isSettledByHand = (item: Item, live: readonly LiveTracker[]): item is TicketItem =>
  item.kind === 'ticket' && !isBead(item) && (!isOutstanding(item) || !isCheckable(item, live.find(one => one.name === item.tracker)))

/** r and o on such a ticket: marks it done, or not done, which is told to Claude. */
async function markTicket($: EngineInterface, item: TicketItem, isOpen: boolean): Promise<void> {
  const key = { project: item.project, tracker: item.tracker, id: item.id }
  try {
    await store.updateTicket(runner($), key, { isOpen }, 'person', toldTo(item, sessionId), now())
  } catch (error) {
    await fail($, 'marking a ticket', error)
  }
  await reload($)
}

/** r: asks for the selected open decision's resolution. */
async function askResolution($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision' || item.status !== 'open') {
    $.ui.toast('Select an open decision to resolve.')
    return
  }
  await closePrompts($)
  await update($, resolvingAtom, () => ({ ...asRead(item), draft: '', isSaving: false }))
  focusField($, 'resolution')
}

/**
 * A resolution was entered; an empty one resolves without words. One refused
 * since the decision was reworded keeps its field, held from then on to the
 * present wording, as a refused reply does ({@link submitReply}).
 */
async function submitResolution($: EngineInterface, decision: AsRead, text: string): Promise<void> {
  await inPress(async () => {
    await saveResolution($, decision, text)
    // It may have been the last of a set that was left (§5.7).
    await sendAtOnce($)
  })
}

/** Settles the decision with the words typed, and closes the field, or gives them back when it was not settled. */
async function saveResolution($: EngineInterface, decision: AsRead, text: string): Promise<void> {
  // Checked and marked in one step, or a second Enter would pass the check too.
  let isTaken = false
  await update($, resolvingAtom, now => {
    isTaken = now !== null && !now.isSaving && isSameItem(now, decision)
    return now === null || !isTaken ? now : { ...now, isSaving: true }
  })
  if (!isTaken) return
  const find = async () => (await read($, itemsAtom)).find(one => isSameItem(one, decision))
  const item = await find()
  const settlement = { status: 'resolved', resolution: text.trim() === '' ? null : text.trim() } as const
  const written = item?.kind === 'decision' ? await settle($, item, settlement, decision.editedAt) : 'done'
  const present = await find()
  await update($, resolvingAtom, now => {
    if (now === null || !now.isSaving || !isSameItem(now, decision)) return now
    if (written === 'done' || present?.kind !== 'decision') return null
    typedResolution = text
    // Only a refusal tells the person of new wording to hold it to.
    return { ...(written === 'refused' ? asRead(present) : decision), draft: text, isSaving: false }
  })
}

/** d: drops the selected open decision, or stops tracking the selected ticket. */
async function dropSelected($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item === undefined) return
  if (item.kind === 'decision') {
    if (item.status !== 'open') {
      $.ui.toast('Only an open decision can be dropped; o reopens this one.')
      return
    }
    // It may have been the last of a set that was left (§5.7).
    await inPress(async () => {
      await settle($, item, { status: 'dropped', resolution: null }, item.editedAt)
      await sendAtOnce($)
    })
    return
  }
  try {
    await store.untrack(runner($), item, item.title, toldTo(item, sessionId), now())
  } catch (error) {
    await fail($, 'untracking a ticket', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** o: reopens the selected settled decision. */
async function reopenSelected($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision' || item.status === 'open') {
    $.ui.toast('Select a resolved or dropped decision to reopen.')
    return
  }
  try {
    const isReopened = await store.reopenDecision(runner($), item, toldTo(item, sessionId), now())
    if (!isReopened) $.ui.toast(`${item.id} is open already, or no longer in the ledger.`)
  } catch (error) {
    await fail($, 'reopening a decision', error)
  }
  await reload($)
}

/** p: asks to promote the selected decision to a bead. */
async function askPromotion($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision') {
    $.ui.toast('Select a decision to promote.')
    return
  }
  if (item.promotedTo !== null) {
    $.ui.toast(`${item.id} is already promoted to ${item.promotedTo}.`)
    return
  }
  await closePrompts($)
  await update($, promotingAtom, () => ({ project: item.project, tracker: item.tracker, id: item.id }))
}

/**
 * y: creates a decision bead in the decision's own project, tracks it in
 * the decision's ledger session, and links the decision to it.
 */
async function promote($: EngineInterface, key: ItemKey): Promise<void> {
  await update($, promotingAtom, () => null)
  const item = (await read($, itemsAtom)).find(one => isSameItem(one, key))
  if (item?.kind !== 'decision') return
  const created = await TRACKER.create(commands($), item.project, 'decision', item.title, promotionDescription(item))
  if ('failure' in created) {
    $.ui.toast(plainText(created.failure))
    return
  }
  const { id } = created
  try {
    const run = runner($)
    const where = { project: item.project, session: item.ledgerSession }
    await trackBead(run, where, { id, title: item.title, status: 'open' })
    const isPromoted = await store.promoteDecision(run, item, id, toldTo(item, sessionId), now())
    $.ui.toast(isPromoted ? `Promoted ${item.id} to ${id}.` : `Created ${id}, but ${item.id} is no longer in the ledger.`)
  } catch (error) {
    await fail($, 'recording a promotion', error)
  }
  await reload($)
}

/** Whether two keys name the same question. */
const isSameQuestion = (a: QuestionKey, b: QuestionKey): boolean => a.project === b.project && a.id === b.id

/** The question of this key as the pane has it, or undefined when it is gone. */
async function questionOf($: EngineInterface, key: QuestionKey): Promise<Question | undefined> {
  return (await read($, questionsAtom)).find(one => isSameQuestion(one, key))
}

/** The selected question, if a question's row is selected and it is still there. */
async function selectedQuestion($: EngineInterface): Promise<Question | undefined> {
  const selected = await read($, selectedAtom)
  return selected?.row === 'question' ? questionOf($, selected) : undefined
}

/** l: shows the questions for the agent in place of the items, or the items again. */
async function switchQuestions($: EngineInterface): Promise<void> {
  await update($, askingShownAtom, isOn => !isOn)
  await update($, selectedAtom, () => null)
  await update($, detailAtom, () => null)
  await update($, openedAtom, () => null)
  await closePrompts($)
}

/**
 * Shows a question whole beneath its row, or folds it away. Either way the
 * person has read what was there, and an answer that is new is so no more.
 */
async function toggleQuestion($: EngineInterface, key: QuestionKey): Promise<void> {
  const question = await questionOf($, key)
  if (question === undefined) return
  await update($, openedAtom, now => (now !== null && isSameQuestion(now, key) ? null : key))
  if (!question.isNew) return
  try {
    await store.seeQuestion(runner($), key, question.said.length)
  } catch (error) {
    await fail($, 'noting that an answer was read', error)
  }
  await reload($)
}

/** n: begins a question for the agent, in the topic shown. */
async function askAgent($: EngineInterface): Promise<void> {
  const path = await shownPath($)
  if (path.tier === 'all') return
  const topic = topicAt(await ledgerOf($), path)
  await beginAsking($, { project: path.project, topic, of: null, draft: '', isSaving: false })
}

/** r: begins a reply on the selected question, or on the one it is pressed beneath. */
async function replyOn($: EngineInterface, key?: QuestionKey): Promise<void> {
  const question = key === undefined ? await selectedQuestion($) : await questionOf($, key)
  if (question === undefined) return
  await beginAsking($, { project: question.project, topic: question.topic, of: question.id, draft: '', isSaving: false })
}

/** e: changes the last message on the selected question, which no agent was given yet and is given none meanwhile. */
async function editMessage($: EngineInterface): Promise<void> {
  const question = await selectedQuestion($)
  const before = question === undefined ? null : changeable(question)
  if (question === undefined || before === null) return
  await beginAsking($, { project: question.project, topic: question.topic, of: question.id, before, draft: before, isSaving: false })
  await holdBack($)
}

/** What is said where a message went to an agent, or was changed, while the person was changing it. */
const givenWords = (id: string, next: string): string =>
  `What you wrote on ${id} went to an agent or was changed elsewhere meanwhile, so it stays as it is. ${next}`

/**
 * Has no chat given the message that the person is changing, for as long as
 * they do, and one that they left go out as it was. Each look says so again,
 * before the last time lapses. Where it was given already, what they typed
 * becomes a reply.
 */
function holdBack($: EngineInterface): Promise<void> {
  holding = holding
    .then(() => holdNow($))
    .catch((error: unknown) => $.ui.log(`ledger-pane: holding a message back: ${String(error)}`, { to: 'debug' }))

  return holding
}

/** See {@link holdBack}. */
async function holdNow($: EngineInterface): Promise<void> {
  const asking = await read($, askingAtom)
  const { of = null, before } = asking ?? {}
  if (heldMessage === null && before === undefined) return
  const isEditing = asking !== null && of !== null && before !== undefined && (await isPaneOpen($))
  const wanted = isEditing ? { key: { project: asking.project, id: of }, before } : null
  const at = await $.clock.now()
  const isSame = wanted !== null && heldMessage !== null && isSameQuestion(wanted.key, heldMessage.key) && wanted.before === heldMessage.before
  if (isSame && at - (heldMessage?.at ?? 0) < HOLD_AGAIN_MS) return
  if (heldMessage !== null && !isSame) {
    const { key } = heldMessage
    heldMessage = null
    await store.releaseQuestion(runner($), key)
  }
  if (wanted === null) return
  if (await store.holdQuestion(runner($), wanted.key, wanted.before)) {
    heldMessage = { ...wanted, at }
    return
  }
  heldMessage = null
  let next: string | null = null
  await update($, askingAtom, now => {
    // One that is on its way finds out by itself.
    if (now === null || now.isSaving || now.before !== wanted.before || now.of !== of) return now
    if (typedAsking === wanted.before) {
      next = 'r replies on it.'
      return null
    }
    next = 'Enter puts down what you typed as a reply.'
    return { ...now, before: undefined, draft: typedAsking }
  })
  if (next !== null) $.ui.toast(givenWords(wanted.key.id, next))
}

/** Opens the field for what the person writes to the agent. */
async function beginAsking($: EngineInterface, asking: Asking): Promise<void> {
  await closePrompts($)
  typedAsking = asking.draft
  await update($, askingAtom, () => asking)
  focusField($, 'asking')
}

/** x: leaves the field; a message that was being changed goes out as it was. */
async function cancelAsking($: EngineInterface): Promise<void> {
  await update($, askingAtom, () => null)
  await holdBack($)
}

/** Whether a question that goes there comes to this chat, as far as it can tell. */
async function isForThisChat($: EngineInterface, ledger: Ledger, to: Place): Promise<boolean> {
  const current = await read($, currentAtom)
  if (current === null || current.project !== to.project) return false
  const [at, id] = [await $.clock.now(), await $.session.id()]
  if (isUnattended()) return false
  const me = ownSign(id, to.project, at)
  if (to.chat !== null) return id === to.chat || me.carries.includes(to.chat)
  if (topicAt(ledger, { tier: 'session', ...current }) !== to.topic) return false

  return !isAnothers({ ...me, topic: to.topic }, await otherChats($, id, at), to)
}

/** Who gets a question that goes there, in a sentence. */
async function getsWords($: EngineInterface, to: Place, isUrgent: boolean): Promise<string> {
  const ledger = await ledgerOf($)
  const name = ledger.topics.find(one => one.project === to.project && one.id === to.topic)?.name ?? null
  return whoGets(await isForThisChat($, ledger, to), name, isUrgent, to.chat !== null)
}

/**
 * What the person wrote to the agent was entered; an empty text says nothing.
 * Its field stays with it until it is saved, and one entered twice is saved
 * once, as with a reply ({@link submitReply}).
 */
async function submitAsking($: EngineInterface, asking: Asking, text: string): Promise<void> {
  const typed = asking.of === null ? typedQuestion(text) : text.trim() === '' ? null : { words: text.trim(), isUrgent: false }
  const isSame = (now: Asking): boolean => now.project === asking.project && now.of === asking.of && now.before === asking.before
  if (typed !== null && typed.words === asking.before?.trim()) {
    await update($, askingAtom, now => (now !== null && !now.isSaving && isSame(now) ? null : now))
    return holdBack($)
  }
  let isTaken = false
  let isGiven = false
  await update($, askingAtom, now => {
    isTaken = now !== null && !now.isSaving && isSame(now)
    if (now === null || !isTaken) return now
    return typed === null ? null : { ...now, isSaving: true }
  })
  if (!isTaken || typed === null) return holdBack($)
  let said: string | null = null
  try {
    const run = runner($)
    if (asking.of === null) {
      const id = await store.putQuestion(run, { project: asking.project, topic: asking.topic, ...typed }, now())
      said = `${id} is put down. ${await getsWords($, { ...asking, chat: null }, typed.isUrgent)}`
    } else {
      const key = { project: asking.project, id: asking.of }
      const known = await questionOf($, key)
      const isUrgent = known?.isUrgent === true
      const to = { ...asking, chat: known?.chat ?? null }
      if (asking.before !== undefined) {
        isGiven = !(await store.changeQuestionWords(run, key, asking.before, typed.words, now()))
        // It is held back no more either way.
        heldMessage = null
        if (!isGiven) said = `Changed ${asking.of}. ${await getsWords($, to, isUrgent)}`
      } else said = (await store.writeOnQuestion(run, key, typed.words, now()))
        ? `Written on ${asking.of}. ${await getsWords($, to, isUrgent)}`
        : `${asking.of} is not in the ledger any more.`
    }
  } catch (error) {
    await fail($, 'saving a question', error)
  }
  if (said !== null) $.ui.toast(said)
  if (isGiven) $.ui.toast(givenWords(asking.of ?? '', 'Enter puts down what you typed as a reply.'))
  await update($, askingAtom, now => {
    if (now === null || !now.isSaving || !isSame(now)) return now
    if (said !== null) return null
    typedAsking = text
    return { ...now, ...(isGiven ? { before: undefined } : {}), draft: text, isSaving: false }
  })
  await holdBack($)
  await reload($)
}

/** Does something to the selected question, and says so; what `act` says is null when it changed nothing. */
async function changeSelected($: EngineInterface, where: string, act: (question: Question, run: Runner) => Promise<string | null>): Promise<void> {
  const question = await selectedQuestion($)
  if (question === undefined) return
  try {
    $.ui.toast((await act(question, runner($))) ?? `${question.id} has changed meanwhile.`)
  } catch (error) {
    await fail($, where, error)
  }
  await reload($)
}

/** c: closes the selected question. */
const closeSelected = ($: EngineInterface): Promise<void> =>
  changeSelected($, 'closing a question', async (question, run) => ((await store.closeQuestion(run, question, now(), question.said.length)) ? `${question.id} is closed.` : null))

/** The most links that are listed beneath what is opened. */
const LINKS_MOST = 9

/** y: copies the newest message of the selected question, or all of the selected item. */
async function copySelected($: EngineInterface, item: Item | undefined): Promise<void> {
  const question = await selectedQuestion($)
  const texts = item === undefined ? [question?.said.at(-1)?.words] : [item.title, ...(item.kind === 'decision' ? [...item.options, item.resolution] : [item.url])]
  const text = texts.filter(one => typeof one === 'string' && one !== '').join('\n')
  if (text !== '') await copyText($, text)
}

/** Puts a text on the clipboard, and says so. */
async function copyText($: EngineInterface, text: string): Promise<void> {
  try {
    const { isCopied } = await $.ui.copy({ text })
    $.ui.toast(isCopied ? 'Copied.' : 'Your terminal took no text to copy.')
  } catch (error) {
    await fail($, 'copying a text', error)
  }
}

/** Opens what a link leads to: a page in the browser, a file of the project in the person's editor. */
async function openLink($: EngineInterface, root: string, target: string): Promise<void> {
  try {
    const { said } = (await programIn($)('open', { root, target })) as { said: string }
    $.ui.toast(said)
  } catch (error) {
    // It is no failure of the ledger's.
    $.ui.toast(`Not opened: ${error instanceof Error ? error.message : String(error)}. ⧉ copies it.`)
  }
}

/** !: marks the selected question urgent, or takes that back. */
const turnUrgent = ($: EngineInterface): Promise<void> =>
  changeSelected($, 'marking a question urgent', async (question, run) => {
    if (!(await store.markUrgent(run, question, !question.isUrgent))) return null
    return question.isUrgent
      ? `${question.id} is not urgent any more.`
      : `${question.id} is urgent. ${await getsWords($, question, true)}`
  })

/** p: asks whether to make a bead of the selected question. */
async function askBead($: EngineInterface): Promise<void> {
  const question = await selectedQuestion($)
  if (question === undefined) return
  await closePrompts($)
  await update($, beadingAtom, () => ({ project: question.project, id: question.id }))
}

/**
 * y: makes a bead of a question in the question's own project, tracks it in
 * the newest ledger session of its topic, and notes it on the question, which
 * stays as it was where `bd` fails.
 */
async function makeBead($: EngineInterface, key: QuestionKey): Promise<void> {
  await update($, beadingAtom, () => null)
  const name = `${key.project} ${key.id}`
  if (beingMade.has(name)) return
  beingMade.add(name)
  try {
    // Another window may have made one since the pane was drawn.
    await reload($)
    const question = await questionOf($, key)
    if (question === undefined) return
    if (question.bead !== null) {
      $.ui.toast(`${question.id} is bead ${question.bead} already.`)
      return
    }
    const { title, description } = beadOf(question)
    const created = await TRACKER.create(commands($), question.project, 'task', title, description)
    if ('failure' in created) {
      $.ui.toast(plainText(`No bead was made of ${question.id}: ${created.failure}`))
      return
    }
    await noteBead($, question, { id: created.id, title, status: 'open' })
  } finally {
    beingMade.delete(name)
  }
}

/** Tracks the bead made of a question, and notes it there. */
async function noteBead($: EngineInterface, question: Question, bead: IssueState): Promise<void> {
  try {
    const run = runner($)
    const ledger = await ledgerOf($)
    const { project, topic } = question
    const current = await read($, currentAtom)
    const session =
      sessionsIn(ledger, project, topic)[0]?.id ?? (current?.project === project ? current.session : ledger.sessions.find(one => one.project === project)?.id)
    if (session !== undefined) await trackBead(run, { project, session }, bead)
    const isNoted = await store.giveQuestionBead(run, question, bead.id)
    $.ui.toast(isNoted ? `${question.id} is bead ${bead.id} now.` : `Bead ${bead.id} was made, but ${question.id} has another by now, or is gone.`)
  } catch (error) {
    await fail($, `noting bead ${bead.id} on ${question.id}`, error)
  }
  await reload($)
}

/** n: asks for a new topic's name, in the project shown. */
async function askNewTopic($: EngineInterface): Promise<void> {
  const path = await shownPath($)
  if (path.tier === 'all') {
    $.ui.toast('Open a project to make a topic in it.')
    return
  }
  await closePrompts($)
  await update($, namingAtom, () => ({ purpose: 'new-topic', project: path.project }))
  focusField($, 'naming')
}

/** e: asks for the selected topic's or ledger session's new name. */
async function askRename($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  let naming: Naming | null = null
  if (selected?.row === 'topic' && selected.topic !== null) {
    naming = { purpose: 'rename-topic', project: selected.project, topic: selected.topic }
  } else if (selected?.row === 'session') {
    naming = { purpose: 'rename-session', project: selected.project, session: selected.session }
  }
  if (naming === null) {
    $.ui.toast('Select a topic or a session to rename.')
    return
  }
  await closePrompts($)
  await update($, namingAtom, () => naming)
  focusField($, 'naming')
}

/** Whether a topic of the project other than `except` already has `name`, compared without regard to case. */
async function isNameTaken($: EngineInterface, project: string, name: string, except: string | null): Promise<boolean> {
  return (await read($, topicsAtom)).some(
    topic => topic.project === project && topic.id !== except && topic.name.toLowerCase() === name.toLowerCase(),
  )
}

/** Acts on a name typed in the pane: a new topic, or a rename. An empty name changes nothing. */
async function submitName($: EngineInterface, naming: Naming, text: string): Promise<void> {
  await update($, namingAtom, () => null)
  const name = text.trim()
  if (name === '') return
  const run = runner($)
  try {
    switch (naming.purpose) {
      case 'new-topic':
        if (await isNameTaken($, naming.project, name, null)) {
          $.ui.toast(`A topic named "${name}" already exists.`)
          return
        }
        await store.findOrCreateTopic(run, naming.project, name, sessionId, now())
        break
      case 'rename-topic':
        if (!(await store.renameTopic(run, { project: naming.project, topic: naming.topic }, name, sessionId, now()))) {
          $.ui.toast(`A topic named "${name}" already exists.`)
        }
        break
      case 'rename-session':
        await store.renameSession(run, { project: naming.project, session: naming.session }, name, sessionId, now())
        break
    }
  } catch (error) {
    await fail($, 'naming', error)
  }
  await reload($)
}

/**
 * The ledger session t files: the selected session row, else the session
 * whose items are shown; null elsewhere, so t never reaches a session the
 * person is not looking at.
 */
const topicTarget = (selected: RowKey | null, path: TierPath): SessionKey | null =>
  selected?.row === 'session'
    ? { project: selected.project, session: selected.session }
    : path.tier === 'session'
      ? { project: path.project, session: path.session }
      : null

/** t: opens the topic picker for the session {@link topicTarget} names. */
async function askTopic($: EngineInterface): Promise<void> {
  const target = topicTarget(await read($, selectedAtom), await shownPath($))
  if (target === null) {
    $.ui.toast('Select a session to add it to a topic.')
    return
  }
  await closePrompts($)
  await update($, pickingAtom, () => target)
  // Where there are topics, a digit picks one.
  const isAnyTopic = (await read($, topicsAtom)).some(topic => topic.project === target.project && topic.archivedAt === null)
  if (!isAnyTopic) focusField($, 'pick-new')
}

/** Files a ledger session under a topic picked, or Unsorted for null. */
async function pickTopic($: EngineInterface, key: SessionKey, topic: string | null): Promise<void> {
  await update($, pickingAtom, () => null)
  try {
    await store.attachSession(runner($), key, topic, sessionId, now())
  } catch (error) {
    await fail($, 'attaching a session', error)
  }
  await reload($)
}

/** Files a ledger session under a topic typed by name, made when the project has none of that name. */
async function pickNewTopic($: EngineInterface, key: SessionKey, text: string): Promise<void> {
  const name = text.trim()
  if (name === '') return
  const existing = (await read($, topicsAtom)).find(
    topic => topic.project === key.project && topic.name.toLowerCase() === name.toLowerCase(),
  )
  if (existing !== undefined && existing.archivedAt !== null) {
    $.ui.toast(`Topic "${existing.name}" is archived; unarchive it first.`)
    return
  }
  try {
    const topic = await store.findOrCreateTopic(runner($), key.project, name, sessionId, now())
    await pickTopic($, key, topic.id)
  } catch (error) {
    await fail($, 'making a topic', error)
  }
}

/** m: opens the merge picker for the selected topic. */
/**
 * m on an item: holds it, to be moved into wherever m is pressed next. The
 * hold outlasts navigation, which is how the target is reached.
 */
async function holdItem($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'item') return
  await closePrompts($)
  await update($, movingAtom, () => ({ project: selected.project, tracker: selected.tracker, id: selected.id }))
}

/**
 * m while an item is held: moves it into the session picked, or into a new
 * session made for it under the topic picked, named after the item.
 */
async function moveHeld($: EngineInterface, held: ItemKey, target: MoveTarget): Promise<void> {
  await update($, movingAtom, () => null)
  try {
    const run = runner($)
    const item = (await read($, itemsAtom)).find(one => isSameItem(one, held))
    if (item !== undefined) {
      const [at, hearer] = [now(), toldTo(item, sessionId)]
      if (target.into === 'session') await store.moveItem(run, held, { project: held.project, session: target.session }, hearer, at)
      else await store.moveItemToNewSession(run, held, target.topic, namedAfter(at, item.title), hearer, at)
    }
  } catch (error) {
    await fail($, 'moving an item', error)
  }
  await reload($)
}

async function askMerge($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'topic' || selected.topic === null) {
    $.ui.toast('Select a topic to merge into another.')
    return
  }
  const source = { project: selected.project, topic: selected.topic }
  await closePrompts($)
  await update($, mergingAtom, () => source)
}

async function mergeInto($: EngineInterface, source: TopicKey, target: string): Promise<void> {
  await update($, mergingAtom, () => null)
  try {
    await store.mergeTopic(runner($), source, target, sessionId, now())
  } catch (error) {
    await fail($, 'merging topics', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** z: archives the selected topic, or makes an archived one active again. */
async function toggleArchive($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  const topic =
    selected?.row === 'topic'
      ? (await read($, topicsAtom)).find(one => one.project === selected.project && one.id === selected.topic)
      : undefined
  if (topic === undefined) {
    $.ui.toast('Select a topic to archive.')
    return
  }
  try {
    await store.archiveTopic(runner($), { project: topic.project, topic: topic.id }, topic.archivedAt === null, sessionId, now())
  } catch (error) {
    await fail($, 'archiving a topic', error)
  }
  await reload($)
}

/**
 * c: makes this Claude Code session continue the selected earlier ledger
 * session of its project: what it captured so far moves there, and
 * captures write there from now on.
 */
async function continueSelected($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  const current = await read($, currentAtom)
  if (selected?.row !== 'session' || current === null || selected.project !== current.project || selected.session === current.session) {
    $.ui.toast('Select an earlier session of this project to continue it.')
    return
  }
  try {
    await inTurn(async () => {
      await store.continueSession(runner($), current.project, current.session, selected.session, sessionId, now())
      // Not one made since for another conversation, after a `/clear`.
      if (link === null || link.key.project !== current.project || link.key.session !== current.session) return
      link = { ...link, key: { project: current.project, session: selected.session } }
      await showLink($, link)
    })
  } catch (error) {
    await fail($, 'continuing a session', error)
  }
  await reload($)
}

/** k: asks to clear the selected project, topic or ledger session. */
async function askClear($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row === 'item') {
    const item = await selectedItem($)
    if (item === undefined || isOutstanding(item)) {
      $.ui.toast('Only a settled item can be cleared; d drops or untracks an open one.')
      return
    }
    await closePrompts($)
    await update($, clearingItemAtom, () => ({ project: item.project, tracker: item.tracker, id: item.id }))
    return
  }
  let target: ClearTarget | null = null
  if (selected?.row === 'project') target = { tier: 'project', project: selected.project }
  if (selected?.row === 'topic' && selected.topic !== null) target = { tier: 'topic', project: selected.project, topic: selected.topic }
  if (selected?.row === 'session') target = { tier: 'session', project: selected.project, session: selected.session }
  if (target === null) {
    $.ui.toast('Select a project, a topic or a session to clear.')
    return
  }
  await closePrompts($)
  await update($, clearingAtom, () => target)
}

/** y: clears the settled item asked about from the ledger; a ticket stays as it is in its tracker. */
async function clearOneItem($: EngineInterface, key: ItemKey): Promise<void> {
  await update($, clearingItemAtom, () => null)
  try {
    await store.clearItem(runner($), key, sessionId, now())
  } catch (error) {
    await fail($, 'clearing an item', error)
  }
  await update($, selectedAtom, () => null)
  await update($, detailAtom, () => null)
  await reload($)
}

/**
 * y: clears the tier asked about. When the tier held this session's own
 * ledger session, a new one is linked so capture goes on: in the same
 * topic for a cleared session, in Unsorted for a cleared topic or project.
 */
async function clear($: EngineInterface, target: ClearTarget): Promise<void> {
  await update($, clearingAtom, () => null)
  const ledger = await ledgerOf($)
  const current = await read($, currentAtom)
  const own = ledger.sessions.find(session => current !== null && session.project === current.project && session.id === current.session)
  const isOwnGone =
    own !== undefined &&
    own.project === target.project &&
    (target.tier === 'project' ||
      (target.tier === 'topic' && own.topic === target.topic) ||
      (target.tier === 'session' && own.id === target.session))
  try {
    const run = runner($)
    await inTurn(async () => {
      const place = target.tier === 'project' && link?.key.project === target.project ? await projectAt($, link.root) : null
      // Gone before what it names is, so nothing is written there meanwhile.
      if (isOwnGone) link = null
      await store.clearTier(run, target, clearSummary(ledger, target).name, sessionId, now())
      if (place !== null) await store.ensureProject(run, target.project, place.root === target.project ? place.remote : null, now())
      if (isOwnGone) await showLink($, await makeLink($, target.tier === 'session' ? (own?.topic ?? null) : null))
    })
  } catch (error) {
    await fail($, 'clearing', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** What `$.ui.open` is given for the pane's background: nothing for opaque, which leaves the surface's own. */
function background(): { backgroundColor?: 'transparent' } {
  return isTransparent ? { backgroundColor: 'transparent' } : {}
}

async function isPaneOpen($: EngineInterface): Promise<boolean> {
  return (await $.ui.panes()).some(pane => pane.id === PANE)
}

/** The folder of the signs that chats give, beside the ledger; the program's `chats.rs` reads it. */
const signs = (path: string): string => `${path.slice(0, path.lastIndexOf('/'))}/chats`

/**
 * Says now and then that this chat is open, so that the terminal view can tell
 * the person when an answer would wait for one that is closed. Only a chat that
 * would be sent the answer says so. One that nobody uses also says that it has
 * had no turn, by which programs and plugins that do not know `attended` pass it over.
 * When its last one began it keeps in `lastTurn`, and its process in `process`, for itself: see {@link recallChat}.
 */
async function giveSign($: EngineInterface): Promise<void> {
  if (dbPath === null || !isInteractive) return
  const at = await $.clock.now()
  const id = await $.session.id()
  const isNew = signed?.id !== id
  keepsSince ??= new Date(at).toISOString()
  const about = { topic: ownTopic, used: isUnattended() ? null : usedAt, leads: hasLed, since: keepsSince, works: isTurnRunning, attended: !isUnattended(), lastTurn: usedAt, process: ownProcess }
  const carries = carried?.id === id ? carried.from : []
  const more = JSON.stringify({ ...about, carries })
  if (!isNew && signed?.more === more && at - (signed?.at ?? 0) < SIGN_MS) return
  const root = await rootOf($)
  const project = signed !== null && signed.root === root ? signed.project : (await projectAt($, root)).root
  const before = signed
  const own = { id, root, project, at, more }
  signed = own
  try {
    await $.fs.write(`${signs(dbPath)}/${id}.json`, JSON.stringify({ project, at, carries, ...about }))
  } catch (error) {
    // It is not said yet: the next look tries again.
    if (signed === own) signed = before
    throw error
  }
  if (!isNew) return
  // Those of chats that ended without a word, as when the computer went off.
  for (const file of await $.fs.list(signs(dbPath))) {
    if (file.name.endsWith('.json') && file.kind === 'file' && at - file.mtimeMs > DAY_MS) await $.fs.remove(`${signs(dbPath)}/${file.name}`)
  }
}

/** Gives the sign once the one before is written, so that the newest stands. */
function renewSign($: EngineInterface): Promise<void> {
  const given = signing.then(() => giveSign($))
  signing = given.catch(() => undefined)

  return given
}

/**
 * Forgets what was known of the chat the pane was beside: another begins, or
 * the plugin was loaded again. That the person has come stays (`hasCome`).
 */
function leaveChat(): void {
  usedAt = quietSince = ownTopic = keepsSince = asked = null
  hasLed = isCompacted = isWakingTurnNext = false
  lost.clear()
}

/**
 * Goes on from the sign that the plugin gave of this very chat before it was
 * loaded again. That the person had come holds for the process that says so: a
 * worker is told more by being stopped and started anew under its ID, and what it
 * is then told would count as theirs. Where either process is not known, they have
 * not come. An older plugin's does not say whether they did,
 * and has its last turn in `used` alone. `path` is where the ledger is, which is
 * not open yet: until it is, no new sign is given, which would undo this one.
 */
async function recallChat($: EngineInterface, path: string): Promise<void> {
  const id = await $.session.id()
  const file = `${signs(path)}/${id}.json`
  if (!(await $.fs.exists(file))) return
  const at = await $.clock.now()
  const sign = readSign(id, String(await $.fs.read(file)), at)
  if (sign?.attended === true && ownProcess !== null && sign.process === ownProcess) hasCome = true
  const began = sign?.lastTurn ?? sign?.used ?? null
  if (sign === null || began === null) return
  usedAt ??= began
  hasLed ||= sign.leads
  keepsSince = sign.since ?? keepsSince
  if (!isTurnRunning) quietSince ??= at
}

/** This chat as its sign tells of it, in the project it writes to. */
const ownSign = (id: string, project: string, at: number): ChatSign => ({
  id,
  project,
  at,
  carries: carried?.id === id ? carried.from : [],
  topic: ownTopic,
  used: isUnattended() ? null : usedAt,
  leads: hasLed,
  since: keepsSince,
  attended: !isUnattended(),
  lastTurn: usedAt,
  process: ownProcess,
})

/** The other chats that are open, by the signs they give. */
async function otherChats($: EngineInterface, id: string, at: number): Promise<ChatSign[]> {
  if (dbPath === null) return []
  const folder = signs(dbPath)
  const files = await $.fs.list(folder).catch(() => [])
  const names = files.filter(file => file.kind === 'file' && file.name.endsWith('.json')).map(file => file.name.slice(0, -'.json'.length))
  // One may end meanwhile, and take its sign away.
  const read = async (chat: string) => readSign(chat, String(await $.fs.read(`${folder}/${chat}.json`)), at)
  const found = await Promise.all(names.filter(chat => chat !== id).map(chat => read(chat).catch(() => null)))

  return found.filter(sign => sign !== null)
}

/** The person's questions that wait in the project, as they are now, and what is known with them. `files` is what the ledger's are like. */
async function readAsked($: EngineInterface, id: string, files: string): Promise<NonNullable<typeof asked>> {
  // Used, it is linked, but for a plugin that was loaded again since. The pane is left as it is.
  const { key } = linkFor(id, await rootOf($)) ?? (await inTurn(() => makeLink($)))
  const { topic, names, questions, heldUntil } = await store.waitingQuestions(runner($), key)
  const found = { id, files, key, names, questions: questions.map(plainQuestion), until: heldUntil === null ? Infinity : Date.parse(heldUntil) }
  asked = found
  ownTopic = topic
  askedNextAt = 0
  if (isCompacted) for (const one of questions) if (one.toldTo === id && one.isTold) lost.add(one.id)
  isCompacted = false

  return found
}

/**
 * Notes these questions as told to this chat, but for those that another was
 * given first, and gives the words it is told them with; null for none.
 */
async function takeAsked($: EngineInterface, due: readonly Question[], me: ChatSign, names: ReadonlyMap<string, string>, coming: Coming) {
  if (due.length === 0) return null
  const told = new Set([...(await store.tellQuestions(runner($), me.project, due, me.id)), ...lost])
  const going = due.filter(one => told.has(one.id))
  asked = null
  if (going.length === 0) return null
  const begins = new Map(going.map(one => [one.id, newFrom(one, me, lost)]))
  for (const { id } of going) lost.delete(id)
  $.ui.toast(going.length === 1 ? `Giving Claude your question ${going[0]?.id}.` : `Giving Claude ${going.length} of your questions.`)
  const how = going.every(one => one.isUrgent) ? 'at once' : coming

  return { ids: going.map(one => one.id), text: toldText(going, how, one => begins.get(one.id) ?? 0, names) }
}

/** Has questions wait again that were noted as told to this chat, by the ID `id` that it had then, and did not reach it: in the ledger, as this process may end. */
async function putBackAsked($: EngineInterface, project: string, ids: readonly string[], id: string): Promise<void> {
  asked = null
  try {
    await store.untellQuestions(runner($), project, ids, id)
  } catch (error) {
    for (const one of ids) lost.add(one)
    throw error
  }
}

/**
 * Gives Claude those of the person's questions that wait for this chat, once:
 * an urgent one now, in the middle of a turn too, and the rest once the chat
 * has been idle for a while, whether or not agents work for it. A message that
 * comes before brings them along: see {@link askedAlong}. A chat that nobody
 * uses is given none. `files` is what the ledger's files are like, by which the
 * questions are read again.
 */
async function giveAsked($: EngineInterface, files: string): Promise<void> {
  if (dbPath === null || !isInteractive || isUnattended() || usedAt === null) return
  const [at, id] = [await $.clock.now(), await $.session.id()]
  const isKnown = asked !== null && asked.id === id && asked.files === files && at <= asked.until
  const { key, names, questions } = isKnown && asked !== null ? asked : await readAsked($, id, files)
  const isPause = !isTurnRunning && !isTurnAwaited && quietSince !== null && at - quietSince >= PAUSE_MS
  if (isHeldBack || at < askedNextAt || !questions.some(one => isPause || one.isUrgent)) return
  // An answer to what Claude asked goes first.
  if (!isTurnRunning && (sending !== null || presses > 0)) return
  askedNextAt = at + ASK_AGAIN_MS
  const me = ownSign(id, key.project, at)
  let due = dueFor(questions, me, await otherChats($, id, at), lost)
  // A turn may have begun meanwhile.
  if (!isPause || isTurnRunning) due = due.filter(one => one.isUrgent)
  const given = await takeAsked($, due, me, names, 'at a pause')
  if (given === null) return
  const isEntering = isTurnRunning || isTurnAwaited
  try {
    // In the middle of a turn it wakes nobody.
    const isUnseen = !isEntering && (await isAdapterChat($))
    const text = isUnseen ? `${given.text}\n\n${WOKEN}` : given.text
    const sent = await $.prompt.submit({ text, ...(isEntering ? { wait: false } : {}) })
    if (sent.drop === undefined) {
      if (!isEntering) isTurnAwaited = true
      return
    }
  } catch (error) {
    $.ui.log(`ledger-pane: giving Claude a question: ${String(error)}`, { to: 'debug' })
  }
  // As with an answer that is not taken: after the next turn.
  isHeldBack = true
  await putBackAsked($, key.project, given.ids, id)
}

/**
 * Those of the person's questions that go to Claude along with a message this
 * chat gets now, whoever sent it: noted as told to it, with the words, and
 * how to have them wait again where the message is not taken. Null for none,
 * as in a chat that nobody uses.
 * The plugin's own prompts do not come here: Claude Code keeps them from its
 * own hook.
 */
async function askedAlong($: EngineInterface): Promise<{ text: string; putBack: () => Promise<void> } | null> {
  if (dbPath === null || !isInteractive || isUnattended()) return null
  const [at, id] = [await $.clock.now(), await $.session.id()]
  const { key, names, questions } = await readAsked($, id, '')
  if (questions.length === 0) return null
  // By this message it is the chat used last.
  const me = { ...ownSign(id, key.project, at), used: at }
  const given = await takeAsked($, dueFor(questions, me, await otherChats($, id, at), lost), me, names, 'with a message')

  return given === null ? null : { text: given.text, putBack: () => putBackAsked($, key.project, given.ids, id) }
}

/** Has the questions seen to that wait for this chat, unless that is under way. Not waited for: a prompt may go in late. */
function seeToAsked($: EngineInterface, files: string): void {
  if (telling !== null) return
  telling = giveAsked($, files)
    .catch((error: unknown) => $.ui.log(`ledger-pane: giving Claude what was asked: ${String(error)}`, { to: 'debug' }))
    .finally(() => {
      telling = null
    })
}

/** Takes the sign away as the chat ends; one left there is soon too old to count. */
async function takeSign($: EngineInterface): Promise<void> {
  if (dbPath === null || signed === null) return
  const { id } = signed
  signed = null
  await $.fs.remove(`${signs(dbPath)}/${id}.json`)
}

/**
 * One look for what other sessions and tools wrote: reads the ledger again
 * for an open pane when its files are not as they were before the read shown,
 * and sends Claude an answer that waits for it. `timer` is the one it was made
 * by, which the look that finds no pane and no person ends; the pane may have
 * been opened again since, with a timer of its own.
 */
async function look($: EngineInterface, timer: Timer): Promise<void> {
  if (isLooking) return
  isLooking = true
  try {
    const isShown = await isPaneOpen($)
    if (!isShown && !isInteractive) {
      timer.cancel()
      return
    }
    if (dbPath === null) return
    const files = await ledgerFiles($, dbPath)
    if (isShown && files !== shownFiles) await reload($)
    // An open pane is kept current meanwhile.
    seeToWaiting($, files)
    await holdBack($)
    seeToAsked($, files)
    await renewSign($)
  } catch (error) {
    $.ui.log(`ledger-pane: looking for changes to the ledger: ${String(error)}`, { to: 'debug' })
  } finally {
    isLooking = false
  }
}

/**
 * Has the person told on their phone, once it is due, which of this chat's new
 * decisions still wait for them, where Claude has not done it when it was asked.
 * What the plugin sends does not reach the phone, but what it is answered shows
 * whether they are at the terminal: then it is tried again, in case they leave
 * without an answer, and Claude, whose every turn costs, is not woken. Once it
 * would go out, Claude is woken to send it. Where trying failed it is tried
 * again a few times. Where the ledger cannot be read, this goes by what is known.
 */
async function tellAway($: EngineInterface): Promise<void> {
  const at = await $.clock.now()
  const fresh = [...untold].filter(([, since]) => since === null).map(([id]) => id)
  for (const id of fresh) untold.set(id, at)
  if (fresh.length > 0) noteStep($, fresh, WAITS)
  const asked = new Map([...untold].map(([id, since]) => [id, since ?? at] as const))
  if (!isDue(at, Math.min(...asked.values()), lastTold) || isClaudeSending(at) || isPromptEntering($, at)) return
  // Before anything is waited for, so that no other look sends it too.
  untold.clear()
  for (const id of asked.keys()) beingTold.add(id)
  // Those that are still to be told, once it is known which.
  let toTell = [...asked.keys()]
  const before = lastTold === null ? null : { at: lastTold.at, restMs: lastTold.restMs }
  const own = { at, restMs: GAP_MS, before }
  lastTold = own
  // One that Claude sent meanwhile stands.
  const noneWent = (): void => {
    if (lastTold === own) lastTold = before
  }
  const failed = (): void => {
    failedTries++
    if (failedTries < MOST_TRIES) tryAgain(toTell)
    else {
      failedTries = 0
      noneWent()
      noteStep($, toTell, 'Let go: it failed too often.')
    }
  }
  const tryAgain = (ids: Iterable<string>): void => {
    // Where Claude sent one meanwhile, its ten minutes hold.
    const isOwn = lastTold === own
    if (isOwn) lastTold = { at, restMs: WAIT_MS }
    const again = [...ids].filter(id => beingTold.has(id))
    if (again.length === 0) return
    for (const id of again) untold.set(id, asked.get(id) ?? at)
    noteStep($, again, isOwn ? AGAIN : WAITS)
    keepTelling($)
  }
  try {
    noteStep($, asked.keys(), DUE)
    const waiting = await leftToTell($, toTell)
    if (waiting.length === 0) {
      noneWent()
      return
    }
    toTell = waiting.map(({ id }) => id)
    noteStep($, toTell, TRIED)
    const answer: unknown = await within($, $.tool.call({ tool: 'PushNotification', message: pushText(waiting), status: 'proactive' }), null)
    failedTries = 0
    noteStep($, toTell, answer === null ? 'Claude Code did not answer.' : `Claude Code answered: ${answerWords(answer)}`)
    noteSendable(answer)
    const sent = answer === null ? 'sent' : sentBy(answer)
    if (sent === 'later') {
      tryAgain(toTell)
      return
    }
    if (sent === 'never') {
      noneWent()
      noteStep($, toTell, 'Let go: Claude Code can send none here.')
      return
    }
    // The answer may have taken long, and waking Claude costs a turn.
    // Until then it is still due, also for a plugin loaded again meanwhile.
    noteStep($, toTell.filter(id => beingTold.has(id)), DUE)
    const askedAt = await $.clock.now()
    const left = await leftToTell($, toTell)
    if (left.length === 0) {
      noneWent()
      return
    }
    toTell = left.map(({ id }) => id)
    // One that Claude sent of others meanwhile is followed by none at once.
    if (isClaudeSending(askedAt) || lastTold !== own) tryAgain(toTell)
    else if (!(await wakeClaude($, left))) noneWent()
  } catch (error) {
    noteStep($, toTell, `Failed: ${plainReason(error instanceof Error ? error.message : String(error))}`)
    failed()
    throw error
  } finally {
    for (const id of asked.keys()) beingTold.delete(id)
  }
}

/**
 * Which of these the person is still to be told of, by the ledger as it is now,
 * and what became of the others noted. None that was called off or sent
 * meanwhile, and none where they turned the notifications off.
 */
async function leftToTell($: EngineInterface, ids: readonly string[]): Promise<{ id: string; title: string }[]> {
  const isOff = await within($, areNotificationsOff($), null)
  if (isOff === null) throw new Error('Claude Code did not say whether the file is there that turns them off')
  if (isOff) {
    noteStep($, ids, 'Not sent: notifications are off.')
    return []
  }
  // Where the ledger does not answer, what is known of them does: better told once too often than not at all.
  const isRead = (await within($, reload($), false)) === true
  if (!isRead) noteStep($, ids, 'The ledger did not answer, so this goes by what is known of it.')
  const items = await read($, itemsAtom)
  // Claude may have sent one meanwhile, or the person called it off.
  const due = ids.filter(id => beingTold.has(id))
  const waiting = waitingAmong(items, due, isRead)
  const gone = due.filter(id => !waiting.some(one => one.id === id))
  if (gone.length > 0) noteStep($, gone, 'Not sent: answered or settled meanwhile.')

  return waiting
}

/** Those of these decisions that still wait, with their questions; by what is known of one that `items` lacks, where the ledger was not read. */
const waitingAmong = (items: readonly Item[], ids: readonly string[], isRead: boolean): { id: string; title: string }[] =>
  ids.flatMap(id => {
    const item = items.find((one): one is DecisionItem => one.kind === 'decision' && one.id === id && one.project === link?.key.project)
    if (item !== undefined) return isWaiting(item) ? [{ id, title: item.title }] : []
    const known = recorded.get(id)

    return isRead || known === undefined ? [] : [{ id, title: known.title }]
  })

/**
 * Wakes Claude to send one, once: what it does not send then is let go. In the
 * middle of a turn, which may be a long one, it is told in that turn. Returns
 * whether the prompt went in: where it did not, no ten minutes begin. Where it
 * did they begin then, since only then does Claude read it.
 */
async function wakeClaude($: EngineInterface, waiting: readonly { id: string; title: string }[]): Promise<boolean> {
  // Of one before it, in a turn that still runs, no more is awaited.
  letGoOfWoken($)
  const waking: Waking = { ids: waiting.map(({ id }) => id), isIn: false, freeSince: null }
  const all = waking.ids
  woken = entering = waking
  noteStep($, waking.ids, WAKES)
  const message = pushText(waiting)
  keepRequest({ message, ids: waking.ids })
  let reason: string
  try {
    const hasTurn = isTurnRunning || isTurnAwaited
    // Before it is submitted: its turn may begin before that returns.
    isWakingTurnNext = !hasTurn
    const sent = await $.prompt.submit({ text: wakeText(message, waking.ids), ...(hasTurn ? { wait: false } : {}) })
    if (sent.drop === undefined) {
      waking.isIn = true
      if (!hasTurn) isTurnAwaited = true
      const at = await $.clock.now()
      // Not where Claude told of them all meanwhile, but where they were called off: it reads the request all the same.
      if (waking.ids.length > 0 || all.some(id => calledOff.has(id))) lastTold = { at, restMs: GAP_MS, before: lastTold?.before === undefined ? lastTold : lastTold.before }
      return true
    }
    reason = sent.drop
  } catch (error) {
    reason = plainReason(error instanceof Error ? error.message : String(error))
  } finally {
    if (entering === waking) entering = null
  }
  isWakingTurnNext = false
  if (woken === waking) woken = null
  noteStep($, waking.ids, `Let go: Claude could not be woken: ${reason}`)

  return false
}

/** Lets go of those that Claude was woken for and did not send, if there are any. */
function letGoOfWoken($: EngineInterface): void {
  if (woken === null) return
  noteStep($, woken.ids, 'Let go: it was not sent, though Claude was woken for it.')
  woken = null
}

/**
 * Whether a prompt that wakes Claude has yet to enter, so that no other is
 * asked for. Once a turn ended without it, or none runs, it should be in within
 * moments: one that is not holds nothing back for good, and is let go.
 */
function isPromptEntering($: EngineInterface, at: number): boolean {
  if (entering === null) return false
  if (!isTurnRunning) entering.freeSince ??= at
  if (entering.freeSince === null || at - entering.freeSince < LONGEST_WAIT_MS) return true
  if (woken === entering) {
    noteStep($, woken.ids, 'Let go: the prompt that was to wake Claude did not reach it.')
    for (const id of woken.ids) beingTold.delete(id)
    woken = null
  }
  entering = null

  return false
}

/** Whether Claude is sending one at this moment. A call that never ends counts no longer than anything else here is waited for. */
function isClaudeSending(at: number): boolean {
  if (claudeSends === null) return false
  claudeSends.seenAt ??= at

  return at - claudeSends.seenAt < LONGEST_WAIT_MS
}

/** Keeps what Claude is given to send. */
function keepRequest(request: Request): void {
  requests = [...requests, request].slice(-REQUESTS_KEPT)
}

/**
 * Calls off what these decisions still wait for, as the person was here. What
 * Claude was asked for already it may send all the same. The ten minutes that
 * began with one that was being told do not count then.
 */
function callOff($: EngineInterface, ids: readonly string[], why: string): void {
  const isGoing = (id: string): boolean => beingTold.has(id) || woken?.ids.includes(id) === true
  const off = ids.filter(id => untold.has(id) || isGoing(id))
  if (off.length === 0) return
  const wasGoing = off.some(isGoing)
  noteStep($, off, `Called off: ${why}.`)
  for (const id of off) calledOff.add(id)
  takeOut(off)
  if (wasGoing && beingTold.size === 0 && woken === null && lastTold?.before !== undefined) lastTold = lastTold.before
}

/** Calls off all that waits. */
function callOffAll($: EngineInterface, why: string): void {
  callOff($, [...new Set([...untold.keys(), ...beingTold, ...(woken?.ids ?? [])])], why)
}

/** Has these decisions wait to be told no more. */
function takeOut(ids: readonly string[]): void {
  for (const id of ids) {
    untold.delete(id)
    beingTold.delete(id)
  }
  if (woken === null) return
  woken.ids = woken.ids.filter(id => !ids.includes(id))
  if (woken.ids.length === 0) woken = null
}

/** Keeps whether one can be sent here, where an answer shows it. */
function noteSendable(answer: unknown): void {
  const isSendable = isSendableBy(answer)
  if (isSendable !== null) isNoneSendable = !isSendable
}

/**
 * Notes what came of one that Claude sent, about the decisions of the request
 * that it followed: once it went out they are told, and the next is ten minutes
 * away. Not so where all of them had been called off before.
 */
async function noteSent($: EngineInterface, ids: readonly string[], isOff: boolean, answer: unknown): Promise<void> {
  noteSendable(answer)
  const isSent = sentBy(answer) === 'sent'
  if (ids.length > 0) noteStep($, ids, `${isSent ? 'Sent by Claude.' : 'Claude tried to send it.'} Claude Code answered: ${answerWords(answer)}`)
  if (!isSent) {
    const left = ids.filter(id => untold.has(id))
    if (left.length > 0) noteStep($, left, WAITS)
    return
  }
  takeOut(ids)
  if (!isOff) lastTold = { at: await $.clock.now(), restMs: GAP_MS }
}

/**
 * What asks Claude, as it records a decision, to tell the person of all
 * that wait; empty where it is not to, as where none can be sent. `isOff` is null where it was not said in
 * time whether they are turned off: then the look a minute later sees to it.
 */
async function askToTell($: EngineInterface, isOff: boolean | null, isRead: boolean): Promise<string> {
  // Only where nobody can be at the session, as `claude -p`. One of `claude --bg`
  // has somebody too, whom its decisions wait for like any other.
  if (isOff !== false || !isInteractive || isNoneSendable) return ''
  const at = await $.clock.now()
  const items = await read($, itemsAtom)
  const wentLately = lastTold !== null && lastTold.restMs === GAP_MS && at - lastTold.at < GAP_MS
  if (wentLately || isClaudeSending(at) || isPromptEntering($, at)) return ''
  const waiting = waitingAmong(items, [...untold.keys()], isRead)
  // The person may have written meanwhile.
  if (waiting.length === 0) return ''
  const ids = waiting.map(one => one.id)
  const message = pushText(waiting)
  noteStep($, ids, ASKED)
  keepRequest({ message, ids })

  return `\n\n${askText(message)}`
}

/** Has the decisions that wait to be told seen to every few moments, for as long as there are any. */
function keepTelling($: EngineInterface): void {
  if (pushes !== null) return
  const timer = $.clock.every(LOOK_MS, () => {
    // Where nobody is at the session nobody is told, unless somebody comes to it.
    if (untold.size === 0 || !isInteractive) {
      timer.cancel()
      if (pushes === timer) pushes = null
      return
    }
    void tellAway($).catch((error: unknown) => $.ui.log(`ledger-pane: sending a notification: ${String(error)}`, { to: 'debug' }))
  })
  pushes = timer
}

/** Where the steps of a chat's notifications are kept, by themselves, so that no other chat writes over them. */
const stepsFile = ($: EngineInterface, chat: string): Promise<string | null> => inLedgerFolder($, `${STEPS_FOLDER}/${chat}.json`)

/** What `asked` comes to, or `other` where it takes longer than anything here should: a call that never ends must not keep a notification. */
async function within<T, O>($: EngineInterface, asked: Promise<T>, other: O, mostMs = LONGEST_WAIT_MS): Promise<T | O> {
  const over = $.clock.sleep(mostMs).then(
    () => other,
    () => new Promise<O>(() => undefined),
  )

  return Promise.race([asked, over])
}

/** Whether the person turned the notifications off. Where that file would be is not known without a home folder, so nothing is sent. */
async function areNotificationsOff($: EngineInterface): Promise<boolean> {
  const file = await inLedgerFolder($, NO_NOTIFICATIONS_FILE)

  return file === null || (await $.fs.exists(file))
}

/**
 * Notes a step of these decisions' notifications, for `/ledger notifications`:
 * of one that never comes, the last says how far it got. It is known at once,
 * and written with nobody waiting; that it cannot be written changes nothing
 * else. One that comes again, as while the person is at the terminal, takes the
 * place of the one before.
 */
function noteStep($: EngineInterface, decisions: Iterable<string>, what: string): void {
  const byChat = new Map<string, string[]>()
  for (const id of decisions) {
    const chat = recorded.get(id)?.chat ?? sessionId
    byChat.set(chat, [...(byChat.get(chat) ?? []), id])
  }
  for (const [chat, about] of byChat) noteIn($, chat, about, what)
}

/** Notes it in the steps of one chat. */
function noteIn($: EngineInterface, chat: string, about: readonly string[], what: string): void {
  const own = stepsOf.get(chat) ?? { steps: [], isRead: false }
  stepsOf.set(chat, own)
  own.steps = [...own.steps.filter(one => one.what !== what || one.decisions.join() !== about.join()), { at: Date.now(), decisions: about, what }].slice(-STEPS_KEPT)
  noting = (noting ?? Promise.resolve())
    .then(async () => {
      const file = await stepsFile($, chat)
      const isFirst = !own.isRead
      if (isFirst) {
        const before = await stepsBefore($, file).catch(() => [])
        own.isRead = true
        own.steps = [...before, ...own.steps].slice(-STEPS_KEPT)
      }
      if (file === null) return
      await $.fs.write(file, JSON.stringify(own.steps))
      if (isFirst) await dropOldSteps($, file)
    })
    .catch((error: unknown) => $.ui.log(`ledger-pane: noting a step of a notification: ${String(error)}`, { to: 'debug' }))
}

/** The steps that were kept before the plugin was loaded, none where there is no file; one that holds something else is an error. */
async function stepsBefore($: EngineInterface, file: string | null): Promise<readonly Step[]> {
  return file !== null && (await $.fs.exists(file)) ? readSteps(String(await $.fs.read(file))) : []
}

/** Takes away the steps of chats that noted none for long. */
async function dropOldSteps($: EngineInterface, own: string): Promise<void> {
  const folder = own.slice(0, own.lastIndexOf('/'))
  const at = await $.clock.now()
  for (const file of await $.fs.list(folder)) {
    if (file.name.endsWith('.json') && file.kind === 'file' && !own.endsWith(`/${file.name}`) && at - file.mtimeMs > 7 * DAY_MS) await $.fs.remove(`${folder}/${file.name}`)
  }
}

/** What became of this chat's last notifications, in words. */
async function sayLastSteps($: EngineInterface): Promise<string> {
  try {
    const chat = await $.session.id()
    const own = stepsOf.get(chat) ?? { steps: [], isRead: false }
    const before = own.isRead ? [] : await within($, stepsFile($, chat).then(file => stepsBefore($, file)), null)
    if (before === null && own.steps.length === 0) throw new Error('their file did not answer')
    const steps = [...(before ?? []), ...own.steps]
    // Of what waited as the plugin was loaded again nobody is told any more.
    const last = new Map(steps.flatMap(({ decisions, what }) => decisions.map(id => [id, what] as const)))
    const lost = [...last].filter(([id, what]) => UNFINISHED.includes(what) && !untold.has(id) && !beingTold.has(id) && woken?.ids.includes(id) !== true).map(([id]) => id)

    return stepsWords(steps) + (lost.length === 0 ? '' : `\n- No longer waiting: ${lost.join(', ')}. The plugin was loaded again meanwhile.`)
  } catch (error) {
    return `What became of the last ones could not be read: ${plainReason(error instanceof Error ? error.message : String(error))}`
  }
}

/** /ledger notifications: turns them on or off for good, in every chat at once, or says how it stands, and what became of the last ones. */
async function turnNotifications($: EngineInterface, to: 'on' | 'off' | 'say'): Promise<string> {
  const file = await inLedgerFolder($, NO_NOTIFICATIONS_FILE)
  try {
    if (file === null) throw new Error('your home folder is not known')
    const isOff = await $.fs.exists(file)
    if (to === 'off') await $.fs.write(file, '')
    else if (to === 'on' && isOff) await $.fs.remove(file)

    const words = notificationsWords(to === 'say' ? !isOff : to === 'on')
    return to === 'say' ? `${words}\n\n${await sayLastSteps($)}` : words
  } catch (error) {
    return `The notifications could not be changed: ${plainReason(error instanceof Error ? error.message : String(error))}`
  }
}

/** Begins the session's looks for what others write, in place of any already going. */
function keepLooking($: EngineInterface): void {
  looks?.cancel()
  const timer = $.clock.every(LOOK_MS, () => void look($, timer))
  looks = timer
}

/** Gives an open pane the background now chosen: opening an open pane again only changes how it is drawn. */
async function repaintPane($: EngineInterface): Promise<void> {
  if (await isPaneOpen($)) await $.ui.open({ id: PANE, title: 'Ledger', ...background() })
}

/** /ledger-background: switches the pane between opaque and transparent for this session, open or not. */
async function toggleBackground($: EngineInterface): Promise<string> {
  isTransparent = !isTransparent
  await repaintPane($)

  return `Ledger background: ${isTransparent ? 'transparent' : 'opaque'} for this session.`
}

/**
 * Has the program copy itself to where the person can start it, and gives the
 * copy's version. An update replaces only a copy that is there, and gives null
 * where there is none.
 */
async function installCopy($: EngineInterface, isUpdate: boolean): Promise<string | null> {
  if (homeFolder === null) throw new Error('your home folder is not known')
  const folder = `${homeFolder}/${DB_FOLDER}/${COPY_FOLDER}`
  const copy = await programIn($, INSTALL_TIMEOUT_MS)('install', { folder, is_update: isUpdate })

  return (copy as { version: string } | null)?.version ?? null
}

/** /ledger-terminal: puts the program where it can be started from any terminal, and says how. */
async function giveTerminal($: EngineInterface): Promise<string> {
  try {
    const version = await installCopy($, false)
    if (version === null) throw new Error('the program made no copy')

    return terminalWords(onWindows, version)
  } catch (error) {
    return `The terminal view could not be put in place: ${plainReason(error instanceof Error ? error.message : String(error))}`
  }
}

/** The person's own folder, by what the system calls it; undefined where it is not said. */
async function personsHome($: EngineInterface, isOnWindows: boolean): Promise<string | undefined> {
  return homeFrom(isOnWindows, { HOME: await $.env.get('HOME'), USERPROFILE: await $.env.get('USERPROFILE') })
}

/** The file that is there while the ledger is turned off; null where nobody can tell where it would be. */
const switchFile = ($: EngineInterface): Promise<string | null> => inLedgerFolder($, SWITCH_FILE)

/** A file of that name in the ledger's folder; null where the person's home folder is not known. */
async function inLedgerFolder($: EngineInterface, name: string): Promise<string | null> {
  try {
    const home = await personsHome($, isWindows(await $.session.machine()))

    return home === undefined ? null : `${home}/${DB_FOLDER}/${name}`
  } catch {
    return null
  }
}

/** Whether the person turned the ledger off. Where that cannot be told it is on. */
async function isSwitchedOff($: EngineInterface): Promise<boolean> {
  const file = await switchFile($)
  try {
    return file !== null && (await $.fs.exists(file))
  } catch {
    return false
  }
}

/** /ledger on, /ledger off: turns the ledger on or off for good, from the next session or reload on. */
async function turn($: EngineInterface, to: 'on' | 'off'): Promise<string> {
  const file = await switchFile($)
  try {
    if (file === null) throw new Error('your home folder is not known')
    if (to === 'off') await $.fs.write(file, '')
    else if (await $.fs.exists(file)) await $.fs.remove(file)

    return switchedWords(to, isTurnedOff)
  } catch (error) {
    return `The ledger could not be turned ${to}: ${plainReason(error instanceof Error ? error.message : String(error))}`
  }
}

/** /ledger: opens the pane, or closes it when it is open. */
async function togglePane($: EngineInterface): Promise<string> {
  if (await isPaneOpen($)) {
    await $.ui.close({ id: PANE })
    return 'Ledger closed.'
  }
  // Opening the pane is a use: it links the session, so the pane opens on
  // the session's own topic.
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  await reload($)
  await $.ui.open({ id: PANE, title: 'Ledger', focus: true, ...background() })
  keepLooking($)
  // Left to run: trackers take seconds, and the open pane shows each answer
  // as it arrives. It rejects only once the plugin is unloaded, with nowhere
  // left to say so.
  if (current !== null) void refreshAll($, current.project).catch(() => undefined)

  return 'Ledger opened.'
}

export const register: Register = (on, options) => {
  // Capped, since a time too long to count back from is no date.
  const retentionDays = typeof options.retention_days === 'number' && options.retention_days > 0 ? Math.min(options.retention_days, LONGEST_KEPT_DAYS) : 30
  isTransparent = options.background === 'transparent'
  trackersFile = typeof options.trackers_file === 'string' ? options.trackers_file.trim() : ''

  on('session.start', async ($, e, next) => {
    // Before anything is waited for: the person may come meanwhile.
    hasCome = false
    isTurnedOff = await isSwitchedOff($)
    if (isTurnedOff) {
      await $.command.register({ name: 'ledger', description: 'The ledger is turned off: /ledger on turns it on' })
      // Open from before the plugin was loaded again.
      if (await isPaneOpen($)) await $.ui.close({ id: PANE })

      return next(e)
    }
    // A desktop app or a phone may have been attached since before the plugin was loaded again, and is not attached anew.
    const surfaces = await $.session.surfaces()
    if (surfaces.some(surface => surface !== 'terminal')) hasCome = true
    isInteractive = e.isInteractive || surfaces.length > 0 || (await isAdapterChat($))
    isBackground = await isInBackground($)
    if (isBackground) ownProcess = await processOf($)
    await $.command.register({ name: 'ledger', description: 'Show or hide the ledger of decisions and tickets, by project, topic and session, print the open decisions here (decisions, decisions all), be told on your phone when one waits (notifications on, off), or turn it off or on (off, on)' })
    await $.command.register({ name: 'ledger-background', description: 'Switch the ledger pane between an opaque and a transparent background for this session' })
    await $.command.register({ name: 'ledger-terminal', description: 'Put the ledger’s terminal view on this computer and show how to start it' })
    await $.tool.register({
      name: TOOL,
      description:
        'Records a decision the person is asked to make, so it is tracked in their ledger pane: open it before ' +
        'asking, edit its title or options while it is open, resolve or drop it once they answer. ' +
        'Not for AskUserQuestion questions, which are recorded on their own. ' +
        'In a title and options a file or a page may be a link, [the design](docs/a.md:40): the person sees the words, and a click opens it.',
      inputSchema: TOOL_SCHEMA,
      isDeferred: false,
    })
    await $.tool.register({
      name: TICKET_TOOL,
      description:
        "Records a ticket (issue, work item) in the person's ledger pane, or updates one already there: any tracker, " +
        'such as github, gitlab, jira or azure. Include the repository in a GitHub or GitLab id (owner/repo#12), ' +
        'and the url when there is one. A bead that already exists is added the same way: tracker bd and its id, ' +
        'and its title and status are read from bd. Only beads created with bd in the shell are recorded on their own. ' +
        "A new one goes in this session, and so in the session's topic, if the person has put it in one.",
      inputSchema: TICKET_SCHEMA,
      isDeferred: false,
    })
    await $.tool.register({
      name: ANSWER_TOOL,
      description:
        'Answers a question that the person put down in their ledger for you (Q-XXXX), to be taken up when it suits the work: ' +
        'give an answer, or ask back. The answer goes into the ledger, where the person reads it, so it has to stand by itself. ' +
        'It is no approval of anything, and only the person closes a question.',
      inputSchema: ANSWER_SCHEMA,
      isDeferred: false,
    })
    await $.tool.register({
      name: QUERY_TOOL,
      description:
        "Lists what the person's ledger holds: the tickets, beads among them, and decisions recorded in this session's topic, " +
        'another topic, this session or the whole project, by status, as IDs and titles, and the questions that the ' +
        'person put down there for you. Give a decision\'s, ticket\'s or question\'s id alone to read all the ledger holds of it; open a bead with bd show. Read-only. Tickets never ' +
        'recorded, and closed items since pruned or cleared, are not listed; each tracker has every one of its own.',
      inputSchema: QUERY_SCHEMA,
      isDeferred: false,
    })
    await start($, retentionDays)
    // They may have come while the ledger was not open yet.
    if (hasCome) sayCome($)
    // A change to the options loads the plugin again under an open pane.
    await repaintPane($)
    if (isInteractive || (await isPaneOpen($))) keepLooking($)
    if (isInteractive) noteBatch($)

    return next(e)
  })

  // A desktop spare starts with no one at it and nothing attached; a person
  // arrives as a client that draws attaches, by when the session's root is
  // already the project they opened it in. The link follows the root at the
  // session's next use, and the topic question is put on the next prompt.
  on('session.attach', async ($, e, next) => {
    if (isTurnedOff) return next(e)
    // A spare may have read the ledger long ago.
    if (!isInteractive) void reload($).then(() => noteBatch($)).catch(() => undefined)
    isInteractive = true
    noteCome($)
    keepLooking($)
    if (untold.size > 0) keepTelling($)

    return next(e)
  })

  // How the person shows in a chat in the background: a terminal that is attached
  // to one raises nothing. This runs on every key, so it waits for nothing.
  on('prompt.edit', ($, e, next) => {
    noteCome($)

    return next(e)
  })

  // A recalled entry of the history is put there without such an event, and only a
  // person recalls one. What else changes the box may be a program's text.
  on('prompt.change', { origin: { kind: 'history' } }, ($, e, next) => {
    noteCome($)

    return next(e)
  })

  // An answer taken and not yet with Claude would be lost with the process. After
  // a `/clear` or a resume that goes on, and what was submitted goes in.
  on('session.end', async ($, e, next) => {
    if (isTurnedOff) return next(e)
    // The person was there to go on elsewhere, and the next conversation knows nothing of what waits.
    if (e.reason === 'clear' || e.reason === 'resume') {
      callOffAll($, e.reason === 'clear' ? 'the chat was cleared' : 'another conversation took its place')
      entering = null
      leftChat = e.sessionId
    }
    try {
      // What it was given is not for the next chat to be reminded of.
      toSettle = null
      if (e.reason !== 'clear' && e.reason !== 'resume') await leaveWaiting($)
      if (heldMessage !== null) {
        const { key } = heldMessage
        heldMessage = null
        await store.releaseQuestion(runner($), key).catch(() => false)
      }
      leaveChat()
      if (e.reason === 'clear') clearedChats = [...clearedChats, e.sessionId]
      else await followPane($, e.sessionId)
    } catch (error) {
      $.ui.log(`ledger-pane: leaving an answer waiting: ${String(error)}`, { to: 'debug' })
    }
    await takeSign($).catch((error: unknown) => $.ui.log(`ledger-pane: taking the chat's sign away: ${String(error)}`, { to: 'debug' }))

    return next(e)
  })

  on('command.run', { command: 'ledger' }, async ($, e) => {
    const to = switchIn(e.args)
    if (to !== null) return { text: await turn($, to) }
    const notifications = notificationsIn(e.args)
    if (notifications !== null && !isTurnedOff) return { text: await turnNotifications($, notifications) }
    const asked = decisionsIn(e.args)
    // Of no use to Claude, which has them, and it would pay for them with each turn.
    if (asked !== null && !isTurnedOff) return { text: await listDecisions($, asked), isTextDisplayOnly: true }

    return { text: isTurnedOff ? OFF_WORDS : await togglePane($) }
  })

  on('command.run', { command: 'ledger-background' }, async $ => ({ text: await toggleBackground($) }))

  on('command.run', { command: 'ledger-terminal' }, async $ => ({ text: await giveTerminal($) }))

  on('turn.start', async ($, e, next) => {
    // A subagent in the background starts turns while the chat is idle too.
    if (e.agentId === undefined) {
      isTurnRunning = true
      const isWaking = isWakingTurnNext
      isWakingTurnNext = false
      if (!isWaking) usedAt = await $.clock.now()
      quietSince = null
    } else hasLed = true

    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    if (isTurnedOff) return next(e)
    // The end of a subagent's turn says nothing of the chat's own.
    if (e.agentId === undefined) {
      isTurnRunning = false
      isTurnAwaited = false
      isHeldBack = false
      sought = null
      foundNone = null
      // The prompt that woke Claude was in this turn, so it is not sent any more.
      if (woken?.isIn === true) letGoOfWoken($)
      quietSince = await $.clock.now()
      if (entering !== null) entering.freeSince ??= quietSince
      const { answer } = e
      if (toSettle !== null && e.reason === 'answer') toSettle = { decisions: toSettle.decisions.filter(({ id }) => !answer.includes(id)), isTurnOver: true }
      // Of one stopped, or that failed, Claude may not have come to the rest.
      else if (toSettle?.isTurnOver === false) toSettle = null
    }
    // Picks up what parallel sessions in this project recorded meanwhile.
    await reload($)

    return next(e)
  })

  // What the chat was given before is in the summary at best: it is given again, once.
  on('session.compact', async ($, e, next) => {
    const done = await next(e)
    if (e.agentId === undefined && done.skip === undefined && e.trigger !== 'precompute') {
      isCompacted = true
      asked = null
      keepsSince = new Date(await $.clock.now()).toISOString()
      if (!isTurnRunning && usedAt !== null) quietSince = await $.clock.now()
    }

    return done
  })

  on('prompt.compose', async ($, e, next) => {
    const composed = await next(e)
    if (dbPath === null || !e.tools.includes(TOOL_NAME)) return composed

    return { sections: [...composed.sections, { id: SECTION_ID, text: PROMPT_SECTION, scope: 'session' }] }
  })

  on('prompt.submit', async ($, e, next) => {
    // What is typed at the computer has shown in the prompt box already.
    if (isFromAfar(e.origin)) noteCome($)
    // The plugin's own do not come here, so the next turn is not begun by one alone.
    isWakingTurnNext = false
    if (dbPath === null) return next(e)
    // As it is now: whoever comes while this is seen to did not write it.
    const isTheirs = isPersons(e.origin)
    // Whoever writes here has seen what was asked before.
    if (isTheirs) callOffAll($, 'you wrote in the chat')
    let context: string[] = []
    try {
      context = await promptContext($, e.text)
    } catch (error) {
      await fail($, 'preparing the prompt’s context', error)
    }
    try {
      if (isTheirs) await recordDraftedReply($, e.text)
    } catch (error) {
      await fail($, 'recording a reply to a decision', error)
    }
    try {
      const chosen = isTheirs ? await takeTypedAnswers($, e.text, e.turnId !== undefined) : null
      if (chosen !== null) context.push(chosen)
    } catch (error) {
      await fail($, 'recording an answer to a decision', error)
    }

    // What a slash command is to do has no room for it.
    const along =
      e.command !== undefined
        ? null
        : await askedAlong($).catch((error: unknown) => {
            $.ui.log(`ledger-pane: giving Claude a question with a message: ${String(error)}`, { to: 'debug' })
            return null
          })
    if (along !== null) context.push(along.text)
    let isTaken = false
    try {
      const entered = await next(context.length === 0 ? e : { ...e, context: [...(e.context ?? []), ...context] })
      isTaken = entered.drop === undefined

      return entered
    } finally {
      if (!isTaken) await along?.putBack().catch((error: unknown) => $.ui.log(`ledger-pane: having a question wait again: ${String(error)}`, { to: 'debug' }))
    }
  })

  on('tool.call', { tool: SHELL_PATTERN }, async ($, e, next) => {
    const result = await next(e)
    if (dbPath === null || 'deny' in result) return result
    const { command } = e as { command?: unknown }
    const effect = TRACKER.effectOf(typeof command === 'string' ? command : '')
    if (!effect.isChanging) return result
    try {
      await captureShell($, effect.isCreating, (result.result as { stdout?: string }).stdout ?? '')
    } catch (error) {
      await fail($, 'recording beads', error)
    }

    return result
  })

  on('tool.call', { tool: 'AskUserQuestion' }, async ($, e, next) => {
    if (e.tool !== 'AskUserQuestion') return next(e)
    // The input has `answers` too, for the dialog to fill. Claude may fill it itself, and where a hook of the person's hands
    // the input back, Claude Code asks nobody and gives that as the result, in which it cannot be told from an answer.
    const { answers: filledIn, ...asked } = e
    const result = await next(filledIn === undefined ? e : asked)
    // The person never saw it, and Claude asks again.
    if (isMalformed(result)) return result
    const answered = 'deny' in result ? undefined : (result.result as DialogResult)
    const isIdleTimeout = answered?.afkTimeoutMs !== undefined
    // A terminal that is attached to a chat in the background raises nothing, and a dialog's answer does not show in the prompt box.
    if (isAnswered(answered)) noteCome($)
    if (dbPath === null) return result
    try {
      await captureQuestions($, e.questions, answered, isIdleTimeout)
    } catch (error) {
      await fail($, 'recording questions', error)
    }

    return result
  })

  // Lets every call through as it is, and only sees what came of it.
  on('tool.call', { tool: 'PushNotification' }, async ($, e, next) => {
    // The plugin tries one itself, which reaches no phone.
    if (e.tool !== 'PushNotification' || dbPath === null || next.origin.plugin !== 'engine' || !isOurs(e.message)) return next(e)
    // What it was not asked to tell of still waits.
    const ids = requestFor(requests, e.message)?.ids ?? []
    // As it is now: a message while it is sent comes too late.
    const isOff = ids.length > 0 && ids.every(id => calledOff.has(id))
    const own: { seenAt: number | null } = { seenAt: null }
    claudeSends = own
    try {
      const result = await next(e)
      await noteSent($, ids, isOff, result).catch((error: unknown) => $.ui.log(`ledger-pane: noting a notification of Claude: ${String(error)}`, { to: 'debug' }))

      return result
    } finally {
      if (claudeSends === own) claudeSends = null
    }
  })

  // The matcher takes built-in names or a pattern; a registered tool is matched by pattern.
  on('tool.call', { tool: TOOL_PATTERN }, async ($, e) => serveTool($, e as unknown as Readonly<Record<string, unknown>>, e.agentId !== undefined))

  on('tool.call', { tool: TICKET_TOOL_PATTERN }, async ($, e) => serveTicket($, e as unknown as Readonly<Record<string, unknown>>))

  on('tool.call', { tool: ANSWER_TOOL_PATTERN }, async ($, e) => serveAnswer($, e as unknown as Readonly<Record<string, unknown>>))

  on('tool.call', { tool: QUERY_TOOL_PATTERN }, async ($, e) => serveQuery($, e as unknown as Readonly<Record<string, unknown>>))

  on('ui.focus', { requestId: PANE }, async ($, e, next) => {
    ringMoves += 1
    const move = ringMoves
    const isNew = await focusRow($, e.element)
    // While it waited, a field may have opened and taken the ring.
    if (move !== ringMoves) return { deny: 'the ring has moved since' }
    const result = await next(e)
    if (isNew && e.element !== undefined && result.deny === undefined) putBack($, e.element)

    return result
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const elements = $.ui.resolve(e)
    const { Box, Button, Link, Text } = elements
    // Mobile has no text field: a resolution is then recorded without
    // words, a topic is picked from those there are, and naming is off.
    const Input = 'Input' in elements ? elements.Input : undefined
    const ledger = await ledgerOf($)
    const current = await read($, currentAtom)
    const error = await read($, errorAtom)
    const readError = await read($, readErrorAtom)
    const trackerFailure = await read($, trackerFailureAtom)
    const settingsProblems = await read($, settingsProblemsAtom)
    const upgradeNotice = await read($, upgradeNoticeAtom)
    const live = await read($, liveTrackersAtom)
    const liveNames = new Set(live.map(tracker => tracker.name))
    const selected = await read($, selectedAtom)
    if (awaitedRow !== null && isSameRow(selected, awaitedRow.key)) {
      awaitedRow.tell()
      awaitedRow = null
    }
    const isShowingSettled = await read($, settledAtom)
    const isFlat = await read($, flatAtom)
    const isShowingHelp = await read($, helpAtom)
    const resolving = await read($, resolvingAtom)
    const replying = await read($, replyingAtom)
    const promoting = await read($, promotingAtom)
    const naming = await read($, namingAtom)
    const picking = await read($, pickingAtom)
    const merging = await read($, mergingAtom)
    const clearing = await read($, clearingAtom)
    const clearingItem = await read($, clearingItemAtom)
    const takingBack = await read($, takingBackAtom)
    const batch = ledger.batch
    const batchWords = batchLine(batch)
    const detail = await read($, detailAtom)
    const moving = await read($, movingAtom)
    const asking = await read($, askingAtom)
    const beading = await read($, beadingAtom)
    const opened = await read($, openedAtom)
    const openedQuestion = opened === null ? undefined : ledger.questions.find(one => isSameQuestion(opened, one))
    const isOpenedOurs = openedQuestion?.waits === true && (await isForThisChat($, ledger, openedQuestion))
    const isAskingShown = await read($, askingShownAtom)
    const isPromptOpen = await read($, promptOpenAtom)
    const path = (await read($, pathAtom)) ?? homePath(ledger, current)
    const width = Math.max(10, e.props.bodyColumns - BUTTON_CHROME)
    const canFlatten = path.tier === 'all' || path.tier === 'project'
    const lines = tierView(ledger, path, { current, isShowingSettled, isFlat: isFlat && canFlatten })
    const indent = path.tier === 'session' ? '' : '  '
    const chosenItem = selected?.row === 'item' ? ledger.items.find(item => isSameItem(item, selected)) : undefined
    const mark = (key: RowKey): string => (isSameRow(selected, key) ? '▸' : ' ')

    const shownItems =
      path.tier === 'all'
        ? ledger.items
        : path.tier === 'project'
          ? ledger.items.filter(item => item.project === path.project)
          : lines.flatMap(line => (line.line === 'item' ? [line.item] : []))
    const counts = countsOf(shownItems)
    const questionsHere = questionsAt(ledger, path)
    const openQuestions = questionsHere.filter(one => one.closedAt === null)
    const newAnswers = openQuestions.filter(one => one.isNew).length
    const chosenQuestion = selected?.row === 'question' ? questionsHere.find(one => isSameQuestion(one, selected)) : undefined
    const topicName = (question: { project: string; topic: string | null }) =>
      ledger.topics.find(topic => topic.project === question.project && topic.id === question.topic)?.name ?? null
    // A row and an option are buttons, which hold no link of their own: what a
    // text leads to is listed beneath what is opened. A surface that is not the
    // terminal opens an address by itself, and may be away from the files.
    const linkRows = (project: string, texts: readonly string[], pad: string) =>
      goalsOf(texts)
        .slice(0, LINKS_MOST)
        .map(({ words, goal }, at) => (
          <Box key={`links-${project}-${at}`} flexWrap="wrap">
            <Text dimColor>
              {pad}↗ {words === goal.target ? '' : `${words}  `}
            </Text>
            {e.surface === 'terminal' ? (
              <Button plain key={`link-${at}`} label={goal.target} onPress={() => openLink($, project, goal.target)} />
            ) : goal.kind === 'web' ? (
              <Link href={goal.target} />
            ) : (
              <Text>{goal.target}</Text>
            )}
            <Text> </Text>
            <Button plain key={`copy-link-${at}`} label="⧉" onPress={() => copyText($, goal.target)} />
          </Box>
        ))
    const beadStatus = (question: Question): string =>
      ledger.items.find(item => isBead(item) && item.project === question.project && item.id === question.bead)?.status ?? ''
    // A session's opening prompt, collapsed to the start of its first line
    // until opened: whole, it can run to pages.
    const opening =
      path.tier === 'session'
        ? ledger.sessions.find(one => one.project === path.project && one.id === path.session)?.firstPrompt || null
        : null
    // Each tier above the one shown is a button that goes straight there;
    // the tier shown, last, is only text. A crumb's key is not a row's
    // JSON, so the focus ring landing on it selects no row (`focusRow`).
    const crumbs = breadcrumb(ledger, path)
    const header = (
      <Box flexDirection="column">
        <Box key="breadcrumb" flexWrap="wrap">
          <Text bold>Ledger · </Text>
          {crumbs.map((crumb, at) =>
            at === crumbs.length - 1 ? (
              <Text key={`crumb-${crumb.path.tier}`} bold>
                {crumb.label}
              </Text>
            ) : (
              <Box key={`crumb-row-${crumb.path.tier}`}>
                <Button plain key={`crumb-${crumb.path.tier}`} onPress={() => navigate($, crumb.path)}>
                  <Text bold>{crumb.label}</Text>
                </Button>
                <Text bold> › </Text>
              </Box>
            ),
          )}
        </Box>
        <Text dimColor>
          {counts.decisions} open decision{counts.decisions === 1 ? '' : 's'} · {counts.tickets} ticket
          {counts.tickets === 1 ? '' : 's'}
          {openQuestions.length === 0 ? '' : ` · ${openQuestions.length} thread${openQuestions.length === 1 ? '' : 's'}`}
          {newAnswers === 0 ? '' : `, ${newAnswers} new answer${newAnswers === 1 ? '' : 's'}`}
        </Text>
        {isAskingShown && (
          <Text key="asking-shown" bold>
            Threads
          </Text>
        )}
        {batchWords !== null && (
          <Text key="batch-line" color="green">
            {batchWords}
          </Text>
        )}
        {opening !== null && (
          <Button
            plain
            key="opened-with"
            label={isPromptOpen ? '▾ Opened with:' : `▸ Opened with: ${clip(opening.replace(/\s+/g, ' ').trim(), width - 16)}`}
            onPress={() => update($, promptOpenAtom, isOn => !isOn)}
          />
        )}
        {opening !== null &&
          isPromptOpen &&
          detailLines(opening, width - 2, false).map((part, at) => (
            <Text key={`p${at}`} dimColor>
              {'  '}
              {part}
            </Text>
          ))}
      </Box>
    )

    const topicRow = selected?.row === 'topic' && selected.topic !== null
    const sessionRow = selected?.row === 'session'
    const sessionOf = (key: SessionKey | null) =>
      key === null ? undefined : ledger.sessions.find(session => session.project === key.project && session.id === key.session)
    const filed = sessionOf(topicTarget(selected, path))
    const pickedTopic = sessionOf(picking)?.topic ?? null
    const heldItem = moving === null ? undefined : ledger.items.find(item => isSameItem(item, moving))
    const target = moving === null || heldItem === undefined ? null : moveTarget(ledger, moving, selected, path)
    const chosenTopic = topicRow ? ledger.topics.find(topic => topic.project === selected.project && topic.id === selected.topic) : undefined
    const isSettledChosen = chosenItem !== undefined && !isOutstanding(chosenItem)
    const clearedTier = selected?.row === 'project' ? 'project' : topicRow ? 'topic' : sessionRow ? 'session' : null
    const hasHeld = chosenItem?.kind === 'decision' ? chosenItem.held !== null : selected !== null && heldBeneath(ledger, selected).length > 0
    // Each key the selection and tier allow, with what it does: the bar
    // shows the label, hovering a key shows its line, and h lists them all.
    const switchKey: ShownKey = {
      key: 'switch-questions',
      hotkey: 'l',
      label: isAskingShown ? 'decisions and tickets' : 'threads',
      about: isAskingShown ? 'goes back to the decisions and tickets' : 'lists your threads with the agent: the questions you put down for it, and its answers',
      onPress: () => switchQuestions($),
    }
    const askKey: ShownKey[] =
      path.tier === 'all' || Input === undefined
        ? []
        : [{ key: 'ask-agent', hotkey: 'n', label: 'ask the agent', about: 'puts down a question that the agent answers when its work allows', onPress: () => askAgent($) }]
    const isPrompting =
      resolving !== null ||
      replying !== null ||
      promoting !== null ||
      naming !== null ||
      picking !== null ||
      merging !== null ||
      clearing !== null ||
      clearingItem !== null ||
      takingBack !== null ||
      asking !== null ||
      beading !== null
    // While something is asked, y says yes to that.
    const copyKey: ShownKey[] =
      isPrompting || (chosenQuestion === undefined && chosenItem === undefined)
        ? []
        : [
            {
              key: 'copy',
              hotkey: 'y',
              label: 'copy',
              about: chosenItem === undefined ? 'copies the newest message' : 'copies the text of this item',
              onPress: () => copySelected($, chosenItem),
            },
          ]
    const helpKey: ShownKey = isShowingHelp
      ? { hotkey: 'h', label: 'hide help', about: 'hides the list of what each key does', onPress: () => update($, helpAtom, isOn => !isOn) }
      : { hotkey: 'h', label: 'help', about: 'lists what each key shown does', onPress: () => update($, helpAtom, isOn => !isOn) }
    const upKey: ShownKey[] = path.tier === 'all' ? [] : [{ hotkey: 'u', label: 'up', about: 'goes up one tier', onPress: () => goUp($) }]
    const questionKeys: ShownKey[] = [
      ...askKey,
      ...(chosenQuestion !== undefined && Input !== undefined
        ? [{ key: 'reply', hotkey: 'r', label: 'reply', about: 'adds to this question, as in a thread, and it waits for the agent again', onPress: () => replyOn($) }]
        : []),
      ...(chosenQuestion !== undefined && Input !== undefined && changeable(chosenQuestion) !== null
        ? [{ key: 'edit-message', hotkey: 'e', label: 'edit', about: 'changes your last message, which no agent has yet; it is held back meanwhile', onPress: () => editMessage($) }]
        : []),
      ...(chosenQuestion !== undefined && chosenQuestion.closedAt === null
        ? [{ key: 'close-question', hotkey: 'c', label: 'close', about: 'closes this question; writing more on it opens it again', onPress: () => closeSelected($) }]
        : []),
      ...(chosenQuestion?.waits === true
        ? [
            chosenQuestion.isUrgent
              ? { key: 'urgent', hotkey: '!', label: 'stop urgent', about: 'lets this question wait until the work allows again', onPress: () => turnUrgent($) }
              : { key: 'urgent', hotkey: '!', label: 'make urgent', about: 'sends this question to the agent at once', onPress: () => turnUrgent($) },
          ]
        : []),
      ...(chosenQuestion !== undefined && chosenQuestion.bead === null
        ? [{ key: 'make-bead', hotkey: 'p', label: 'make a bead', about: 'creates a bead of this question with bd, after a y; it then waits for no answer', onPress: () => askBead($) }]
        : []),
      switchKey,
      isShowingSettled
        ? { hotkey: 's', label: 'hide done', about: 'hides closed questions again', onPress: () => update($, settledAtom, isOn => !isOn) }
        : { hotkey: 's', label: 'show done', about: 'shows closed questions', onPress: () => update($, settledAtom, isOn => !isOn) },
      ...copyKey,
      ...upKey,
      helpKey,
    ]
    const itemKeys: ShownKey[] = [
      ...(chosenItem?.kind === 'decision' && chosenItem.status === 'open'
        ? [{ hotkey: 'r', label: 'resolve', about: 'settles this decision with the answer you type, or none', onPress: () => askResolution($) }]
        : []),
      ...(hasHeld
        ? [
            {
              hotkey: 'w',
              label: 'take back',
              about: `takes back ${chosenItem === undefined ? 'every answer held in there, after a y' : 'the answer held to this decision'}; it is not sent`,
              onPress: () => askTakeBack($),
            },
          ]
        : []),
      batch.isOn
        ? { hotkey: 'b', label: 'send', about: 'sends every answer that is held, in all projects, and holds no more', onPress: () => switchBatch($, true) }
        : {
            hotkey: 'b',
            label: 'batch',
            about: 'holds what you answer until you press b again, or a chat has no question left; then each gets its answers together',
            onPress: () => switchBatch($, false),
          },
      ...(chosenItem !== undefined && isSettledByHand(chosenItem, live)
        ? [
            isOutstanding(chosenItem)
              ? { hotkey: 'r', label: 'done', about: 'marks this ticket done in the ledger; tickets in their trackers are untouched', onPress: () => markTicket($, chosenItem, false) }
              : { hotkey: 'o', label: 'reopen', about: 'makes this ticket open again in the ledger; tickets in their trackers are untouched', onPress: () => markTicket($, chosenItem, true) },
          ]
        : []),
      ...(chosenItem !== undefined && isOutstanding(chosenItem)
        ? [
            chosenItem.kind === 'ticket'
              ? { hotkey: 'd', label: 'untrack', about: 'stops listing this ticket in the ledger; tickets in their trackers are untouched', onPress: () => dropSelected($) }
              : { hotkey: 'd', label: 'drop', about: 'settles this decision as no longer needing an answer; o reopens it', onPress: () => dropSelected($) },
          ]
        : []),
      ...(chosenItem?.kind === 'decision' && chosenItem.status !== 'open'
        ? [{ hotkey: 'o', label: 'reopen', about: 'makes this settled decision open again', onPress: () => reopenSelected($) }]
        : []),
      ...(chosenItem?.kind === 'decision' && chosenItem.promotedTo === null
        ? [{ hotkey: 'p', label: 'promote', about: "creates a bd decision bead holding this decision's options and answer, after a y", onPress: () => askPromotion($) }]
        : []),
      ...(path.tier === 'project' && Input !== undefined
        ? [{ hotkey: 'n', label: 'new topic', about: 'makes a topic in this project to group sessions; t on a session adds it', onPress: () => askNewTopic($) }]
        : []),
      ...(filed !== undefined
        ? [
            filed.topic === null
              ? { hotkey: 't', label: 'add to topic', about: 'files this session and its items under a topic, or a new one you name', onPress: () => askTopic($) }
              : { hotkey: 't', label: 'move to topic', about: 'moves this session and its items to another topic, a new one, or Unsorted', onPress: () => askTopic($) },
          ]
        : []),
      ...((topicRow || sessionRow) && Input !== undefined
        ? [{ hotkey: 'e', label: 'rename', about: `renames this ${topicRow ? 'topic' : 'session'}`, onPress: () => askRename($) }]
        : []),
      ...(heldItem === undefined && chosenItem !== undefined
        ? [{ hotkey: 'm', label: 'move', about: 'holds this item to move it: then m on another session or topic puts it there; x lets it go', onPress: () => holdItem($) }]
        : []),
      ...(heldItem === undefined && topicRow
        ? [{ hotkey: 'm', label: 'merge', about: 'moves every session of this topic into another topic, then deletes this one', onPress: () => askMerge($) }]
        : []),
      ...(moving !== null && target !== null
        ? [
            target.into === 'session'
              ? { key: 'move-here', hotkey: 'm', label: 'move here', about: 'puts the held item in this session', onPress: () => moveHeld($, moving, target) }
              : {
                  key: 'move-here',
                  hotkey: 'm',
                  label: 'move to a new session',
                  about: 'puts the held item in a new session made here, named after it',
                  onPress: () => moveHeld($, moving, target),
                },
          ]
        : []),
      ...(chosenTopic !== undefined
        ? [
            chosenTopic.archivedAt === null
              ? { hotkey: 'z', label: 'archive', about: 'hides this topic from the project and the topic question; its sessions are kept', onPress: () => toggleArchive($) }
              : { hotkey: 'z', label: 'unarchive', about: 'shows this topic again and offers it in the topic question', onPress: () => toggleArchive($) },
          ]
        : []),
      ...(sessionRow && current !== null && selected.session !== current.session && selected.project === current.project
        ? [{ hotkey: 'c', label: 'continue here', about: 'makes this Claude Code session write to this earlier session from now on', onPress: () => continueSelected($) }]
        : []),
      ...(clearedTier !== null
        ? [{ hotkey: 'k', label: 'clear', about: `deletes this ${clearedTier} and everything in it from the ledger, after a y; tickets in their trackers are untouched`, onPress: () => askClear($) }]
        : isSettledChosen
          ? [{ hotkey: 'k', label: 'clear', about: 'deletes this settled item from the ledger, after a y; tickets in their trackers are untouched', onPress: () => askClear($) }]
          : []),
      isShowingSettled
        ? { hotkey: 's', label: 'hide done', about: 'hides settled items, finished sessions, archived topics and quiet projects again', onPress: () => update($, settledAtom, isOn => !isOn) }
        : { hotkey: 's', label: 'show done', about: 'shows settled items, finished sessions, archived topics and quiet projects', onPress: () => update($, settledAtom, isOn => !isOn) },
      ...(canFlatten
        ? [
            isFlat
              ? { hotkey: 'i', label: 'tiers', about: 'goes back to the tiers beneath this one', onPress: () => update($, flatAtom, isOn => !isOn) }
              : { hotkey: 'i', label: 'items', about: 'lists every outstanding item beneath this tier, without its tiers', onPress: () => update($, flatAtom, isOn => !isOn) },
          ]
        : []),
      // In a project that key makes a topic; there the questions' list has it.
      ...(path.tier === 'project' ? [] : askKey),
      switchKey,
      ...copyKey,
      ...upKey,
      helpKey,
    ]
    const shownKeys = isAskingShown ? questionKeys : itemKeys
    const keys = (
      <Box flexDirection="column">
        <Box flexWrap="wrap" columnGap={2}>
          {shownKeys.map(shown => (
            <Box key={`key-${shown.hotkey}`} hover={{ scope: `about-${shown.hotkey}` }}>
              <Button plain key={shown.key} hotkey={shown.hotkey} label={shown.label} onPress={shown.onPress} />
            </Box>
          ))}
        </Box>
        {isShowingHelp && ownVersion !== '' && <Text dimColor>{`ledger-pane ${ownVersion}`}</Text>}
        {isShowingHelp
          ? shownKeys.map(shown => (
              <Box key={`help-${shown.hotkey}`}>
                <Text dimColor>
                  {shown.hotkey} {shown.label}: {shown.about}
                </Text>
              </Box>
            ))
          : shownKeys.map(shown => (
              <Box key={`about-${shown.hotkey}`} display="none" hover={{ scope: `about-${shown.hotkey}`, display: 'flex' }}>
                <Text dimColor>
                  {shown.hotkey} {shown.label}: {shown.about}
                </Text>
              </Box>
            ))}
      </Box>
    )

    const resolvingItem = resolving === null ? undefined : ledger.items.find(item => isSameItem(item, resolving))
    const replyingItem = replying === null ? undefined : ledger.items.find(item => isSameItem(item, replying))
    const promotingItem = promoting === null ? undefined : ledger.items.find(item => isSameItem(item, promoting))
    const pickable = (project: string, except: string | null) =>
      ledger.topics.filter(topic => topic.project === project && topic.archivedAt === null && topic.id !== except).slice(0, PICKABLE)

    const isReplyToClaude = replying !== null && !replying.raiser.startsWith(store.OTHER_AGENT)
    const prompts = (
      <Box flexDirection="column">
        {heldItem !== undefined && (
          <Box flexDirection="column">
            <Text bold>
              Moving {itemName(heldItem)} {heldItem.title}: m on a session, an item in one, or a topic puts it there
            </Text>
            {!isPrompting && <Button plain key="cancel-move" hotkey="x" label="cancel move" onPress={() => update($, movingAtom, () => null)} />}
          </Box>
        )}
        {resolvingItem !== undefined && resolving !== null && (
          <Box flexDirection="column">
            <Text bold>Resolve {resolvingItem.id}: {resolvingItem.title}</Text>
            {Input !== undefined ? (
              <Input
                key="resolution"
                label="Resolution"
                placeholder="what was decided (optional)"
                value={resolving.draft === '' ? undefined : typedResolution}
                onInput={(value: string) => {
                  typedResolution = value
                }}
                submitLabel="resolve"
                autoFocus
                onSubmit={(value: string) => submitResolution($, resolving, value)}
              />
            ) : (
              <Button plain key="confirm-resolve" hotkey="y" label="resolve" onPress={() => submitResolution($, resolving, '')} />
            )}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, resolvingAtom, () => null)} />
          </Box>
        )}
        {replying !== null && Input !== undefined && (
          <Box flexDirection="column">
            <Text bold>
              Reply to {replying.id}
              {replyingItem === undefined ? '' : `: ${replyingItem.title}`}
            </Text>
            <Input
              key="reply"
              label="Reply"
              placeholder={isReplyToClaude ? 'your answer' : 'what to tell the agent that raised it'}
              value={replying.draft === '' ? undefined : typedReply}
              onInput={(value: string) => {
                typedReply = value
              }}
              submitLabel="save"
              autoFocus
              onSubmit={(value: string) => submitReply($, replying, value)}
            />
            <Button plain hotkey="x" label="cancel" onPress={() => update($, replyingAtom, () => null)} />
          </Box>
        )}
        {asking !== null && Input !== undefined && (
          <Box flexDirection="column">
            <Text bold>
              {asking.of !== null
                ? asking.before === undefined
                  ? `Reply on ${asking.of}`
                  : `Edit your message on ${asking.of} (held back meanwhile)`
                : `Ask the agent, in ${topicName(asking) === null ? 'no topic' : `topic ${topicName(asking)}`}; ! first makes it urgent`}
            </Text>
            <Input
              key="asking"
              label="To the agent"
              placeholder="answered when its work allows"
              value={asking.draft === '' ? undefined : typedAsking}
              onInput={(value: string) => {
                typedAsking = value
              }}
              submitLabel={asking.before === undefined ? 'put down' : 'send'}
              rows={Math.min(EDIT_ROWS, (asking.before ?? '').split('\n').length)}
              autoFocus
              onSubmit={(value: string) => submitAsking($, asking, value)}
            />
            <Button plain key="cancel-asking" hotkey="x" label={asking.before === undefined ? 'cancel' : 'leave it as it was'} onPress={() => cancelAsking($)} />
          </Box>
        )}
        {beading !== null && (
          <Box flexDirection="column">
            <Text bold>
              Make a bead of {beading.id} in {projectName(beading.project)}? It then waits for no answer, and stays listed until you close it.
            </Text>
            <Box columnGap={2}>
              <Button plain key="confirm-bead" hotkey="y" label="create" onPress={() => makeBead($, beading)} />
              <Button plain key="cancel-bead" hotkey="x" label="cancel" onPress={() => update($, beadingAtom, () => null)} />
            </Box>
          </Box>
        )}
        {promotingItem !== undefined && promoting !== null && (
          <Box flexDirection="column">
            <Text bold>Create a decision bead for {promotingItem.id} in {projectName(promotingItem.project)}?</Text>
            <Box columnGap={2}>
              <Button plain hotkey="y" label="create" onPress={() => promote($, promoting)} />
              <Button plain hotkey="x" label="cancel" onPress={() => update($, promotingAtom, () => null)} />
            </Box>
          </Box>
        )}
        {naming !== null && Input !== undefined && (
          <Box flexDirection="column">
            <Text bold>{naming.purpose === 'new-topic' ? 'New topic' : 'Rename'}</Text>
            <Input key="naming" label="Name" placeholder="a name" submitLabel="save" autoFocus onSubmit={(value: string) => submitName($, naming, value)} />
            <Button plain hotkey="x" label="cancel" onPress={() => update($, namingAtom, () => null)} />
          </Box>
        )}
        {picking !== null && (
          <Box flexDirection="column">
            <Text bold>{pickedTopic === null ? `Add ${picking.session} to a topic:` : `Move ${picking.session} to:`}</Text>
            {pickable(picking.project, pickedTopic).map((topic, index) => (
              <Button plain key={`pick-${topic.id}`} hotkey={String(index + 1)} label={topic.name} onPress={() => pickTopic($, picking, topic.id)} />
            ))}
            {pickedTopic !== null && (
              <Button plain key="pick-unsorted" hotkey="0" label="Unsorted" onPress={() => pickTopic($, picking, null)} />
            )}
            {Input !== undefined && (
              <Input key="pick-new" label="New topic" placeholder="a new topic's name" submitLabel="file" onSubmit={(value: string) => pickNewTopic($, picking, value)} />
            )}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, pickingAtom, () => null)} />
          </Box>
        )}
        {merging !== null && (
          <Box flexDirection="column">
            <Text bold>Merge {ledger.topics.find(topic => topic.project === merging.project && topic.id === merging.topic)?.name ?? merging.topic} into:</Text>
            {pickable(merging.project, merging.topic).map((topic, index) => (
              <Button plain key={`merge-${topic.id}`} hotkey={String(index + 1)} label={topic.name} onPress={() => mergeInto($, merging, topic.id)} />
            ))}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, mergingAtom, () => null)} />
          </Box>
        )}
        {clearingItem !== null && (
          <Box flexDirection="column">
            <Text bold>
              Clear {itemName(clearingItem)} {ledger.items.find(item => isSameItem(item, clearingItem))?.title ?? ''}
              {' '}from the ledger? Tickets in their trackers are untouched.
            </Text>
            <Box columnGap={2}>
              <Button plain key="confirm-clear-item" hotkey="y" label="clear" onPress={() => clearOneItem($, clearingItem)} />
              <Button plain key="cancel-clear-item" hotkey="x" label="cancel" onPress={() => update($, clearingItemAtom, () => null)} />
            </Box>
          </Box>
        )}
        {takingBack !== null && (
          <Box flexDirection="column">
            <Text bold>
              {takingBack.length === 1 ? 'Take back the answer held in there? It is not sent.' : `Take back the ${takingBack.length} answers held in there? They are not sent.`}
            </Text>
            <Box columnGap={2}>
              <Button plain key="confirm-take-back" hotkey="y" label="take back" onPress={() => takeBack($, takingBack)} />
              <Button plain key="cancel-take-back" hotkey="x" label="cancel" onPress={() => update($, takingBackAtom, () => null)} />
            </Box>
          </Box>
        )}
        {clearing !== null && (
          <Box flexDirection="column">
            <Text bold>{clearQuestion(clearing.tier, clearSummary(ledger, clearing))}</Text>
            <Box columnGap={2}>
              <Button plain key="confirm-clear" hotkey="y" label="clear" onPress={() => clear($, clearing)} />
              <Button plain hotkey="x" label="cancel" onPress={() => update($, clearingAtom, () => null)} />
            </Box>
          </Box>
        )}
      </Box>
    )

    const askedAt = Date.parse(now())
    const listed = isShowingSettled ? questionsHere : openQuestions
    const closed = questionsHere.length - openQuestions.length
    const questionBody = [
      ...listed.map(question => {
        const key: RowKey = { row: 'question', project: question.project, id: question.id }
        const row = <Button plain key={JSON.stringify(key)} label={`${mark(key)}${labels(questionRow(question, beadStatus(question), askedAt))}`} onPress={() => press($, key)} />
        if (opened === null || !isSameQuestion(opened, question)) return row
        const gets = whoGets(isOpenedOurs, topicName(question), question.isUrgent, question.chat !== null)
        return (
          <Box key={`${JSON.stringify(key)}+detail`} flexDirection="column">
            {row}
            {isLate(question, askedAt) && <Text color="yellow">{'    '}It has waited for more than a day.</Text>}
            {detailLines(labels(questionDetail(question, beadStatus(question), gets)), width - 4, false).map((part, at) => (
              <Text key={`q${at}`}>
                {'    '}
                {part}
              </Text>
            ))}
            {linkRows(question.project, question.said.map(one => one.words), '    ')}
            {question.said.at(-1)?.who === 'agent' && Input !== undefined && (
              <Button plain key={`reply-${question.id}`} label="    reply" onPress={() => replyOn($, question)} />
            )}
          </Box>
        )
      }),
      ...(listed.length === 0 ? [<Text key="no-questions" dimColor>No threads here.</Text>] : []),
      ...(closed > 0 && !isShowingSettled ? [<Text key="closed-questions" dimColor>{closed} closed; s shows them</Text>] : []),
    ]

    const body = lines.map((line, index) => {
      switch (line.line) {
        case 'heading':
          return <Text key={`h${index}`} bold>{line.text}</Text>
        case 'fold':
          return <Text key={`f${index}`} dimColor>{line.text}</Text>
        case 'tier': {
          const counted = line.counts === '' ? '' : `  ${line.counts}`
          return (
            <Button
              plain
              key={JSON.stringify(line.key)}
              label={`${mark(line.key)}${line.label}${counted}`}
              onPress={() => press($, line.key)}
            />
          )
        }
        case 'item': {
          const key: RowKey = { row: 'item', project: line.item.project, tracker: line.item.tracker, id: line.item.id }
          const row = (
            <Button
              plain
              key={JSON.stringify(key)}
              label={`${mark(key)}${indent}${labels(rowLabel(line.item, isCarriedOver(line.item, sessionId), liveNames))}`}
              onPress={() => press($, key)}
            />
          )
          if (detail === null || !isSameItem(detail.key, line.item)) return row
          const pad = `${indent}    `
          const decision = line.item.kind === 'decision' ? line.item : undefined
          const awaiting = decision === undefined ? null : answerLine(decision)
          const reply = decision === undefined ? null : replyText(decision)
          const held = decision === undefined ? null : heldText(decision)
          // An open decision always has the row for a reply, options or not.
          // A prompt open in the pane numbers its own choices with the
          // digits; the options give theirs up meanwhile, so a digit presses
          // the prompt's choice and never sends an answer by surprise.
          const optionRows =
            decision?.status !== 'open' ? null : (
              <Box key={`${JSON.stringify(key)}+options`} flexDirection="column" paddingLeft={pad.length}>
                {held !== null &&
                  detailLines(labels(held), width - pad.length - 2, false).map((part, at) => (
                    <Text key={`w${at}`} color={decision.held?.stands === true ? 'green' : 'yellow'}>
                      {part}
                    </Text>
                  ))}
                {awaiting !== null && <Text dimColor>{awaiting}</Text>}
                {reply !== null &&
                  detailLines(labels(reply), width - pad.length - 2, false).map((part, at) => (
                    <Text key={`r${at}`} dimColor>
                      {'  '}
                      {part}
                    </Text>
                  ))}
                {decision.options.map((option, at) => (
                  <Button
                    plain
                    key={`option ${decision.project} ${decision.id} ${at}`}
                    hotkey={!isPrompting && at < PICKABLE ? String(at + 1) : undefined}
                    label={!isPrompting && at < PICKABLE ? labels(option) : `${at + 1}. ${labels(option)}`}
                    onPress={() => answerWith($, decision, option)}
                  />
                ))}
                {(Input !== undefined || (!isRaisedElsewhere(decision) && !batch.isOn)) && (
                  <Button plain key={`option ${decision.project} ${decision.id} else`} label="Something else…" onPress={() => draftReply($, decision)} />
                )}
              </Box>
            )
          const text =
            line.item.kind === 'decision'
              ? [...(optionRows === null ? [awaiting, reply] : []), decisionDetail(line.item, ledger.sessions)]
                  .filter(part => part !== null)
                  .join('\n')
              : ticketText(line.item, detail)
          return (
            <Box key={`${JSON.stringify(key)}+detail`} flexDirection="column">
              {row}
              {optionRows}
              {detailLines(labels(text), width - pad.length, detail.shows === 'answer' && detail.isCut).map((part, at) =>
                detail.shows === 'failure' && at === 0 ? (
                  <Text key={`d${at}`} color="red">
                    {pad}
                    {part}
                  </Text>
                ) : (
                  <Text key={`d${at}`} dimColor>
                    {pad}
                    {part}
                  </Text>
                ),
              )}
              {linkRows(line.item.project, decision === undefined ? [line.item.title, text] : [decision.title, ...decision.options, text], pad)}
            </Box>
          )
        }
      }
    })

    return (
      <Box flexDirection="column">
        {header}
        {error !== null && <Text color="red">Ledger error: {error}</Text>}
        {readError !== null && <Text color="red">Ledger error: {readError}</Text>}
        {upgradeNotice !== null && <Text color="yellow">{upgradeNotice}</Text>}
        {trackerFailure !== null && (
          <Text color="yellow">
            {TRACKER.name} did not answer ({trackerFailure}); bead statuses may be stale
          </Text>
        )}
        {settingsProblems.map((problem, at) => (
          <Text key={`settings-${at}`} color="yellow">
            Tracker settings: {problem}
          </Text>
        ))}
        {keys}
        {!e.props.isFocused && <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>}
        {prompts}
        {isAskingShown ? questionBody : body}
        {!isAskingShown && shownItems.some(item => isOutstanding(item) && isCarriedOver(item, sessionId)) && (
          <Text dimColor>↩ recorded in another session</Text>
        )}
      </Box>
    )
  })
}
