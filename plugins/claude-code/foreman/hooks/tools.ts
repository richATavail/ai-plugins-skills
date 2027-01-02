/**
 * The tools the plugin gives Claude. The program checks what they are called
 * with and words the refusals, so these only say what there is to ask for.
 */

/** The tools' names; Claude calls one as `mcp__foreman__<name>`. */
export type ToolName = 'state' | 'piece' | 'follow_up' | 'plan' | 'worker' | 'compact'

/** One of the tools. */
export type Tool = {
  name: ToolName
  description: string
  inputSchema: Readonly<Record<string, unknown>>
  /** Whether its description waits until Claude asks for it. */
  isDeferred: boolean
}

const text = (description: string) => ({ type: 'string', description }) as const
const texts = (description: string) => ({ type: 'array', items: { type: 'string' }, description }) as const
const oneOf = (values: readonly string[], description: string) => ({ type: 'string', enum: values, description }) as const
const object = (properties: Readonly<Record<string, unknown>>, required: readonly string[], description?: string) => ({
  type: 'object',
  properties,
  required,
  additionalProperties: false,
  ...(description === undefined ? {} : { description }),
})

const STEPS = ['quick', 'review', 'second_review', 'system', 'full'] as const

export const TOOLS: readonly Tool[] = [
  {
    name: 'state',
    isDeferred: false,
    description:
      'For a session that coordinates agents: where all work of this project stands, read from git, the reviews, the ledger and the jobs that ran. One page: ' +
      'context size, jobs, pieces and what each still lacks, what is due, questions that wait, what the person approved and in what scope. Go by it instead of memory, ' +
      'and call it after a compaction, before you plan, and before you say where something stands. It shows nothing that is done.',
    inputSchema: object(
      {
        piece: text('one piece, such as W-12: everything on it, with its files, results, logs, reviews and the notes of its agents'),
        only: oneOf(['context', 'done', 'worktrees', 'tasks'], 'context: only the size of your context. done: search the finished pieces, with the fields below. worktrees: which are in use, hold work that has not landed, or are free, and how large. tasks: with piece, all that it was given to do, whole'),
        words: text('done: words in the name, tickets, sections or branch'),
        wave: text('done: its wave'),
        day: text('done: the day it was finished, 2026-12-26'),
        from: { type: 'integer', description: 'done, tasks: how many to pass over' },
        measure: { type: 'boolean', description: 'worktrees: count the sizes anew where they are older than 10 minutes; takes up to 40 s' },
      },
      [],
    ),
  },
  {
    name: 'piece',
    isDeferred: true,
    description:
      'Records a piece of work (its own branch, usually its own worktree) or a wave (several pieces checked and landed together) in foreman. Say only what git cannot show: ' +
      'stages and steps are worked out, never ticked. start: once its branch exists. Then name its ID, W-12, in the task of each agent on it: foreman adds to that ' +
      'task what earlier agents left there, and how to keep notes. ' +
      'start_wave: name, which is what it is called by from then on, and branch. change: any field; wave "" takes it out of one. drop: with why. landed: only where git cannot show it, as after a squash, with commit. ' +
      'holds: why the result of step still counts though the code changed since. did: a step of the project\'s own was done that nothing shows, with its report. explain: why it landed without a check, when foreman asks. ' +
      'Where the person set a workflow for its kind, start with task has the piece go through all its steps by itself: foreman starts each, reads how it ended, and tells you once it is ready to merge or needs you. Start nobody on it and report nothing of it until then. go_on does that for a piece that is there already, or has one that stopped go on. stop takes it back into your hands. answer_flag: text for the person, who flagged a finished piece.',
    inputSchema: object(
      {
        action: oneOf(['start', 'start_wave', 'change', 'go_on', 'stop', 'drop', 'landed', 'holds', 'did', 'explain', 'answer_flag'], 'what to do'),
        piece: text('which piece, W-12; for all but start and start_wave: a new one gets its ID in the answer'),
        wave: text('the wave it lands with; or, without piece, the wave that is meant'),
        name: text('a few words that the person will recognize'),
        kind: text(
          'which results it needs: code, data, platform, spec, chore, or one of the project\'s own, which the state page names. data: stored data and file formats, with a second blind review. platform: with a run on another system. spec: a specification alone. chore: small and fully specified',
        ),
        branch: text('its branch; can be left out with worktree'),
        worktree: text('its folder, whole path'),
        before: text('the piece it comes before in the order of work'),
        tickets: texts('ticket IDs'),
        sections: texts('sections of the specification it implements'),
        read: texts('files to read about it, such as its brief, plan and rulings'),
        rows: texts('rows of the plan that it works on, where its tickets do not say it'),
        waits_for: texts('decisions in the ledger that hold it up, D-7KQ2; an empty list once none does'),
        leave_out: { type: 'object', additionalProperties: { type: 'string' }, description: `steps it does without, each with the reason, which the person sees: ${STEPS.join(', ')}, or one of the project's own` },
        task: text('start, go_on: what the piece is to do, as a task that stands by itself, where it is to go through its steps by itself. go_on after a stop: what is to be done now. Its workers get the first task and the last one given, and are only told of those between: say again what of them still holds'),
        why: text('drop, stop, holds and explain: the reason, in one line'),
        step: text('holds and did: which step. start with task, go_on: the one to begin with; for go_on, where not the one it stopped at, and also one that only an if_failed names, which mends what was found'),
        report: text('did: a file of the project, a review or a decision of the ledger'),
        part: text('holds: which part of the full checks'),
        commit: text('landed: the commit on the main branch'),
        text: text('answer_flag: your answer, one line'),
      },
      ['action'],
    ),
  },
  {
    name: 'follow_up',
    isDeferred: true,
    description:
      'Keeps what would be lost at a compaction. add: something to do later, shown when it is due: at once, when a piece or wave lands, or when a decision is settled; or given to you as a prompt, at a time or once a usage limit has started anew. ' +
      'done and drop: takes one off, by its number. pr_point: something that the pull request of a piece or wave has to say; keep it when you learn it. pr_points: all of a wave or piece, ' +
      'to write the pull request from. owe: something still owed that outlives its piece, such as a promise or a gap left on purpose; it ends only by done or drop with why. note: a line for the person; never needed. approve: keeps a decision that the person answered themselves in the ledger as ' +
      'standing approval, for as long as the work goes on. An approval that the person gives in the chat is lost at a compaction unless you put it into the ledger, settled with their words quoted.',
    inputSchema: object(
      {
        action: oneOf(['add', 'done', 'drop', 'pr_point', 'pr_points', 'owe', 'note', 'approve'], 'what to do'),
        what: text('add: what is to be done. pr_point, owe: one, as it is to be kept. note: what to say'),
        several: texts('pr_point, owe: more than one at once'),
        piece: text('the piece it is about, W-12'),
        wave: text('pr_point, pr_points, owe: the wave, in place of a piece'),
        corrects: { type: 'integer', description: 'pr_point, owe: the number of the one that this takes the place of' },
        why: text('done and drop, of what is owed: how it was settled, or why it is not owed'),
        when: object({ lands: text('a piece or wave'), settled: text('a decision, D-7KQ2'), at: text('a time where the person is, 2026-12-31T13:00'), reset: text('a usage limit that starts anew: week, or 5 hours') }, [], 'add: when it is due, one of these; at once where it is left out'),
        id: { type: 'integer', description: 'done and drop: its number' },
        decision: text('approve: the decision, D-7KQ2'),
      },
      ['action'],
    ),
  },
  {
    name: 'plan',
    isDeferred: true,
    description:
      'For work of many waves: keeps its plan, so that no table of it is kept by hand. Rows have a title, an order and what they come after; pieces are tagged with rows, by themselves where a ticket of theirs is in the row. ' +
      'When work reaches the main branch, the rows update by themselves, and you are told what is ready next. show gives what is open, a line each: call it before you pick a wave. ' +
      'Say begin when you take up a row and built once it has only to land: the person sees by it what you do now. Say done when foreman asks and nothing more is to come. Rulings and long reasons stay in your documents; link them. ' +
      'A row goes into a release by its target. release shows one, with what it lacks and what to do next: call it when the person says to build and release a version. Once its list is closed, a row goes in or out, also as a part of one that is in it, only with a decision that names the release and the row, and that the person answered with yes since: give one choice that begins with Yes.',
    inputSchema: object(
      {
        action: oneOf(['show', 'create', 'add', 'change', 'tickets', 'begin', 'built', 'done', 'hold', 'free', 'drop', 'release', 'rename', 'approve', 'import', 'close'], 'tickets moves tickets into row, or out of all; begin opens a built row again; free ends hold, done or drop'),
        row: text('one row, by its ID P-1.7 or its label; with show everything on it'),
        several: texts('begin, built, done: more rows at once'),
        rows: {
          type: 'array',
          description: 'create, add, change: the rows; they may name each other by label. A list that is given replaces the old one',
          items: object(
            {
              row: text('change: which row'),
              label: text('a short name of yours, G2'),
              title: text('what it is about'),
              group: text('the row that it is a part of, one level deep'),
              before: text('the row that it goes before in the order'),
              after: texts('rows that have to be done first'),
              beside: texts('rows not to work on at the same time, as with files of both'),
              waits_for: texts('decisions of the ledger that hold it up; it is ready once they are answered'),
              tickets: texts('its tickets; of an epic all below it count'),
              links: { type: 'object', additionalProperties: texts('what it points to'), description: 'by kind: decision, design, report, review, pr, commit' },
              target: text('what it is needed for: the release that it goes into'),
              note: text('one line, such as why it comes now or was put off'),
              done_on: text('add: the day it was done, 2026-12-02, for work that was finished before this plan; its pull request goes into links'),
              complete: { type: 'boolean', description: 'no more is to come: it is done by itself once all landed and no ticket is open' },
            },
            [],
          ),
        },
        name: text('create, rename: its name'),
        about: text('create, rename: what it is about, a few sentences'),
        tickets: texts('tickets: which'),
        why: text('the reason: needed for hold and drop, and kept for any change'),
        until: text('hold: until what'),
        decision: text("create, approve: the ledger's decision with which the person approved it. add, change, release: the one with which they had a list closed, or a closed one changed"),
        all: { type: 'boolean', description: 'show: finished rows too' },
        target: text('show: only rows needed for this. release: which'),
        step: oneOf(['show', 'close', 'begin', 'out'], "release: show it, which is the default; close its list, with the person's decision on it as it is; begin once they said to build and release it; out once it is published"),
        mended: text('release: a small fault that you mended on the way, which is in no row; one line'),
        file: text('import: a file that foreman plan --export wrote'),
      },
      ['action'],
    ),
  },
  {
    name: 'worker',
    isDeferred: true,
    description:
      'Starts a worker on a piece that goes on in the background, in the worktree of the piece, also when this chat ends or is compacted; for short work an agent of this chat is better. The person switches such workers on in their own settings. ' +
      'start gives it a task that has to stand by itself, as with an agent. foreman knows its piece, watches it, and tells you once it is done, failed, or waits for the person: do not look after it, and do not record it. tell has it go on in the same conversation with something more; one at work gets that once it is done. stop ends it, and it can be told to go on after that.',
    inputSchema: object(
      {
        action: oneOf(['start', 'tell', 'stop'], 'what to do'),
        piece: text('start: the piece, W-12; it needs a worktree, and has one worker at a time'),
        name: text('start: what it does, in a few words that the person will recognize'),
        task: text('start: what it is told to do. tell: what it is told now'),
        type: text("start: worker-120k or another of foreman's sizes, by how much the work has to hold at once; or a type of agent of the project. The smallest of foreman's where it is left out"),
        model: text("start: its model, such as sonnet; the person's usual one where it is left out"),
        worker: { type: 'integer', description: 'tell, stop: its number' },
      },
      ['action'],
    ),
  },
  {
    name: 'compact',
    isDeferred: true,
    description:
      'Compacts this session once your turn is over, with your own words on what to keep; you are then prompted with the state page and go on. Choose a moment when no agent has just handed in. ' +
      "Say in keep the person's rules and constraints word for word, what you were about to do, and what stands in no file. Leave out where the work stands: the page has that. " +
      'With agent it compacts nobody: it says what the summary of that agent is to keep when Claude Code compacts it at its own limit. Its task, its files and what is left are kept anyway.',
    inputSchema: object(
      {
        keep: text('what the summary keeps'),
        agent: text('the ID of an agent of yours at work, to say this for its next compaction in place of your own'),
        anyway: { type: 'boolean', description: 'compact though foreman named something half done' },
      },
      ['keep'],
    ),
  },
]
