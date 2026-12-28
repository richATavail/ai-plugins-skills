/**
 * The tools the plugin gives Claude, in place of shell commands: no path and no
 * finding's text is then read by a shell, which differ between systems. The
 * program checks what it is given and words the refusals, so these only say what
 * there is to ask for.
 */
import type { Job } from './program.ts'

/** The tools' names; Claude calls one as `mcp__adversarial-review__<name>`. */
export type ToolName = 'review_start' | 'review_target' | 'review_run' | 'review_note' | 'review_delete'

/** One of the tools. */
export type Tool = {
  name: ToolName
  description: string
  inputSchema: Readonly<Record<string, unknown>>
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
const list = (items: unknown, description: string) => ({ type: 'array', items, description })

const CWD = text("a folder of the project, when that is not the one this session started in; leave it out with code, whose paths start from there")
const RUN = text("the run: its folder, a file in it such as report.html, or its ID")

/** The parts of a selection, whose paths start from `start`. */
const selection = (start: string) => ({
  paths: texts(`what is picked: files and folders, from ${start}`),
  exclude: texts(`what is excluded, from ${start}`),
  keep: texts('flagged folders that are to be reviewed, from the root'),
  leave_out: list(
    object({ path: text('the folder, from the root'), reason: text('why, for the report') }, ['path', 'reason']),
    'folders you leave out: dependencies, build output, generated code',
  ),
  parts: list(
    object({ id: text('P1, P2 and so on'), paths: texts('files and folders, from the root; the nearest one decides') }, ['id', 'paths']),
    'what each reviewer reads',
  ),
})
const CODE = selection('the folder the session started in')

const SCOPES = oneOf(
  ['branch', 'uncommitted', 'staged', 'commit', 'tree', 'patch'],
  'branch: all since the branch left base. uncommitted: what is not committed. These two are read from the live files. The others are an ' +
    'exact state, which the reviewer reads from a copy while work goes on: what is staged, a commit, a tree, or base with a patch applied',
)

/** What the kinds of a change need besides; `start` is where a patch's path starts. */
const change = (start: string) => ({
  scope: SCOPES,
  base: text(
    'branch: the branch to compare with. staged and patch: a commit or tree, HEAD when left out. commit: likewise, its parent when left out. ' +
      'tree: needed, but for a second look. For the next patch of a stack, the tree that the start before it gave',
  ),
  commit: text('commit: which one'),
  tree: text('tree: which one'),
  patch: text(`patch: the file, from ${start}`),
  unit: text('the only file or folder whose changes count, from the root'),
})

const PROGRAM = object(
  {
    build: text('the command that builds it, run in the top folder of the copy; the best choice, since what is built there can only be of the reviewed state'),
    path: text('with build: where the program is then, from that folder. Without: the whole path of a program that is there already'),
    built_from: text('without build: the commit or tree it was built from, which has to be the reviewed one. Never guess it'),
    kind: oneOf(['debug', 'release'], 'which build it is; leave out where you do not know'),
    none: { type: 'boolean', description: 'true for no program, also where the settings name one' },
    set: { type: 'boolean', description: 'true, and nothing else, for the one that the person’s settings have ready for when it is asked for' },
  },
  [],
  'for an exact state: a program that the reviewer may run on small projects of its own. Left out, it is as the person’s settings have it',
)

const BUILDING = oneOf(
  ['none'],
  'none where nothing may be built or run just now, as while a timing test is on: the reviewer only reads. Left out, it may build, by the lines that the person’s settings have for the project. Not with a program',
)

const SINCE = text(
  'for a second look: the run of an earlier review of an exact state. The change is then what came since that state, and the reviewer checks off what was found there. Goes with staged, commit, tree or patch. To have only a mend looked at, as after a merge, give base too: the change is then what came after that, and the earlier findings are checked off all the same; the start says what is not looked at. For a patch, base stays what it is applied to. Of two blind reviews name either: the findings of both are handed over',
)

const SECOND = object(
  {
    profile: text('a profile by its name in the settings, for its model and effort; the checklist and documents are the first one’s'),
    model: text('a model by its name in the settings; left out, the profile’s or the default'),
    effort: oneOf(['low', 'medium', 'high', 'xhigh', 'max'], 'how hard it thinks; left out, the profile’s or the default'),
    goal: text(
      'what must be true, for the second alone, as in goal; an empty text for a blind one. Left out, it is the first one’s. With goal alone the model and effort are the first one’s',
    ),
  },
  [],
  'for an exact state: has a second reviewer look at the same, blind to the first, with at least one of these. Another model shows what the first overlooks; another goal suits a large change, such as whether its rule is right, and what a person meets. It costs a second review, so it is for changes that can lose data or cannot be taken back',
)

const CHECKS = list(
  object(
    {
      command: text('the command, as it was run'),
      passed: { type: 'boolean', description: 'whether it passed' },
      output: text('what it showed; for a failed one the reviewer is given the end of it'),
    },
    ['command', 'passed'],
  ),
  'tests and linters that the writer ran on just this, as they said. The reviewer is told the commands and what failed, never that one passed. Only where the person allowed it',
)

const RECHECKED = object(
  {
    finding: text('the earlier finding, by its ID in your brief'),
    says: oneOf(['gone', 'still_there', 'cannot_tell'], 'whether its failure scenario still happens; still_there is also recorded as a finding of your own'),
    why: text('what you traced or ran, and what you saw'),
  },
  ['finding', 'says', 'why'],
  'for a second look: what became of something the earlier review found; a later one takes its place',
)

const LOOK_AT = texts(
  'places and questions about them, up to ten, that the reviewer is given only with the answer to its first conclusion, which it may then revise. They ask and never state: not that something is right, wrong or done',
)

const FINDING = object(
  {
    id: text('F1, F2 and so on, in the order you record them, or as you were told'),
    severity: oneOf(['high', 'medium', 'low'], 'how bad it is, as the brief defines it'),
    dimension: text('the check that found it'),
    file: text('where it is, from the root; leave out when it is in no single place'),
    line: { type: 'integer', description: 'the line in that file' },
    summary: text('one sentence that names the defect'),
    failure_scenario: text('one concrete case: the input or state, and the wrong result'),
    evidence: text('what you ran or read to confirm it, and what you saw'),
    also_at: texts('other places with the same defect: file:line - a few words'),
    verdict: oneOf(['confirmed', 'plausible'], 'confirmed only when you traced or ran the scenario'),
    status: oneOf(['open'], 'always open'),
    older: { type: 'boolean', description: 'for a change: true for a high or medium defect that was there before and has nothing to do with it; it does not count against the change' },
    replaces: { type: 'boolean', description: 'true to correct the finding of yours that has this ID, by giving all of it once more; what it said before is kept' },
  },
  ['id', 'severity', 'dimension', 'summary', 'failure_scenario', 'verdict'],
  'a defect you confirmed',
)

const GAP = object(
  {
    what: text('what was not checked'),
    kind: oneOf(
      ['left_out', 'could_not_run', 'taken_on_trust'],
      'you could have looked and did not; you lacked something to run it; or you believed a statement in the code, a comment or a commit',
    ),
    why: text('why, in a sentence'),
  },
  ['what', 'kind', 'why'],
  'something you did not check and that could hide a defect',
)

const CONCLUSION = object(
  {
    reviewer: text('your reviewer name, such as P1 or D2; leave out when you were given none'),
    says: oneOf(
      ['ready', 'ready_after', 'not_yet'],
      'whether what you reviewed can go in: as it is, once the findings in after are dealt with, or not yet',
    ),
    after: texts('ready_after: the IDs of the findings to be dealt with first'),
    why: text('why, in a sentence or two'),
  },
  ['says', 'why'],
  'your conclusion, once you have recorded all else; a later one takes its place',
)

const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'] as const

/** The tools, as Claude reads of them. */
export const TOOLS: readonly Tool[] = [
  {
    name: 'review_start',
    description:
      'Starts an independent review by yourself, without a question to the person: for a session that coordinates other work. Only when the ' +
      'person asked for reviews, or their instructions for this project say when; it costs money, and works only where they allowed it in ' +
      'their settings. Makes the run and the reviewer’s whole brief, and gives the agents to launch, with their model and effort, what that ' +
      'comes to, and what to do afterward. A person who wants a review now types /adversarial-review instead.',
    inputSchema: object(
      {
        cwd: text('the project or worktree to review, when that is not the folder this session started in; the paths of code and of a patch start there'),
        change: object(
          change('cwd'),
          ['scope'],
          'the change to review; or give code',
        ),
        code: object(selection('cwd'), ['paths'], 'existing code or a text to review as it stands, in place of change; without parts one reviewer reads it all'),
        model: text('a model by its name in the settings; left out, the profile’s or the default'),
        effort: oneOf(EFFORTS, 'how hard the reviewer thinks; left out, the profile’s or the default'),
        profile: text('a set of choices by its name in the settings, such as plan for a plan or a design'),
        goal: text(
          'what must be true, in the words of the person or the task; never what was done, or that it works. Leave out for a blind review',
        ),
        goal_source: oneOf(['argument', 'tracker'], 'where the goal is from, when it is from a tracker'),
        variant: oneOf(['generic', 'wovenspec'], 'only where the project has a wovenspec.toml: wovenspec if its tools are connected here'),
        described: text('what is reviewed, in one line, for the report'),
        program: PROGRAM,
        building: BUILDING,
        since: SINCE,
        checks: CHECKS,
        second: SECOND,
        look_at: LOOK_AT,
      },
      ['described'],
    ),
  },
  {
    name: 'review_target',
    description:
      'For /adversarial-review of existing code: measure says which files a selection covers, with their lines, what is left out and why, ' +
      'and which folders still need your decision (flagged); divide checks that every file goes to exactly one reviewer, and gives the ' +
      'scope that review_run start asks for. Changes nothing.',
    inputSchema: object({ action: oneOf(['measure', 'divide'], 'what to do'), cwd: CWD, code: object(CODE, ['paths'], 'the selection') }, [
      'action',
      'code',
    ]),
  },
  {
    name: 'review_run',
    description:
      'The runs of /adversarial-review. settings gives what is set here, with the files that were read, the one behind each value that is no default (from; a review that a session starts takes model and effort from the person’s own file alone), and whether the folder of the reviewers’ copies was found among Claude Code’s permissions (copies); start begins one that a person asked for, writes the reviewer’s ' +
      'brief, and gives the agents or the workflow to launch; finish ends one and gives ' +
      'the report, the conclusion, what was not checked, counts and high findings, in older those that were there before the change, in look_at what came of the places that were asked about, what it cost at list prices, and for an exact state in moved_on how the worktree differs from it by now, what became of an earlier review’s findings in earlier and in since_gap what came after it and was not looked at, whether a program that was there was replaced meanwhile, what the reviewers left of their trials, and in holds what the review holds on disk, once what git ignores in the reviewer’s copy, such as build output, was removed; list and find say where runs stand, what they hold on disk now, what in one cannot be read, and, where the worktrees of a repository share one place for them, the root that its files are in; list cuts what a run was asked to a line, and find has it whole; set records what became of findings, or of what was not checked; compare puts the two reviews of a start with second, or any two of one state, side by side, and keeps which of their findings are one defect; verdicts records what ' +
      'verifiers made of them; close marks a run whose findings are all dealt with, and names in not_followed_up what nobody checked since; reopen undoes that. Never edit a run’s files yourself.',
    inputSchema: object(
      {
        action: oneOf(['settings', 'start', 'finish', 'list', 'find', 'set', 'compare', 'verdicts', 'close', 'reopen'], 'what to do'),
        cwd: CWD,
        run: text('finish, find, set, compare, verdicts, close, reopen: the run’s folder, a file in it such as report.html, or its ID'),
        change: object(
          {
            ...change('the folder the session started in'),
            dimensions: texts('deep only: the names of the dimensions that are run, in order; their reviewers are D1, D2 and so on'),
          },
          ['scope'],
          'start: the change to review; or give code',
        ),
        code: object(
          {
            ...CODE,
            scope: text('the scope that divide gave for what the person confirmed'),
            dimensions: texts('deep only: the names of the dimensions that are run, each with a reviewer for every part'),
          },
          ['paths', 'parts', 'scope'],
          'start: the existing code to review, in place of change',
        ),
        choices: object(
          {
            goal: text('the goal in the person’s own words; leave out for a blind review'),
            goal_source: oneOf(['none', 'argument', 'tracker'], 'where the goal is from'),
            variant: oneOf(['generic', 'wovenspec'], 'which review'),
            mode: oneOf(['base', 'deep'], 'one reviewer for each part, or one for each dimension'),
            profile: text('a profile by its name in the settings'),
            reviewer_model: text('the model’s name in the settings; left out, the profile’s or the default'),
            reviewer_effort: oneOf(EFFORTS, 'how hard the reviewer thinks; left out, the profile’s or the default'),
            verifier_model: text('deep only: the verifiers’ model by its name in the settings; left out, the default'),
            described: text('what is reviewed, in one line, for the report'),
          },
          ['goal_source', 'variant', 'mode', 'described'],
          'start: what was decided',
        ),
        program: PROGRAM,
        building: BUILDING,
        since: SINCE,
        second: SECOND,
        look_at: LOOK_AT,
        with: text('compare: another finished run of the same state, base and paths, which need not have been started together with this one; left out, the other of its pair'),
        same: list({ type: 'array', items: { type: 'string' } }, 'compare: the findings that are one defect, each pair as the ID in this run and the ID in the other; empty where none is. It is kept in both, if they lie in one folder, and a run keeps one partner. Left out, compare only tells'),
        failed: texts('finish: the reviewers that did not finish, such as P2, or D2 of a deep review'),
        is_failed: { type: 'boolean', description: 'finish: true when no reviewer finished' },
        status: text(
          'list: only pending, resolved, closed or unreadable runs. set: what the findings are now: fixed, invalid (its premise is wrong), deferred or open',
        ),
        findings: texts('set: the findings’ IDs, all changed or none'),
        gaps: texts('set, in place of findings: the IDs of what was not checked, such as N1, with resolution for what was done about it or where it went; without status and severity'),
        resolution: text('set: what changed, why it is invalid, or where a deferred one went; needed for several at once, and for gaps'),
        severity: oneOf(['high', 'medium', 'low'], 'set: how bad whoever acts on the findings holds them to be, where they say so; the reviewer’s stays beside it'),
        command: text('set: the command that showed what became of the findings; goes with showed'),
        showed: text('set: what that command showed'),
        verdicts: list(
          object(
            {
              id: text('the finding'),
              refuted: { type: 'boolean', description: 'whether it does not hold' },
              verdict: oneOf(['confirmed', 'plausible'], 'how sure that is'),
              reason: text('why, in a sentence'),
            },
            ['id', 'refuted', 'verdict', 'reason'],
          ),
          'verdicts: one for each finding a verifier checked',
        ),
        by: oneOf(['agent', 'person'], 'close: who dealt with the findings'),
        note: text('close: the commit or tracker ID, or what was done'),
      },
      ['action'],
    ),
  },
  {
    name: 'review_note',
    description:
      'For a reviewer of /adversarial-review: records one thing in the run it was given, at the moment it is confirmed: a finding, a check ' +
      'it made, something it did not check, what became of an earlier finding, files it read in full, or last its conclusion. A note that is refused was not recorded; mend what is named and send it again.',
    inputSchema: object(
      {
        cwd: CWD,
        run: text('the run’s folder, as your brief gives it'),
        finding: FINDING,
        check: object(
          { name: text('what was checked'), covered: text('what you examined, in one or two sentences') },
          ['name', 'covered'],
          'a check you made, whether or not it found anything',
        ),
        not_checked: GAP,
        rechecked: RECHECKED,
        conclusion: CONCLUSION,
        read: object(
          { reviewer: text('your reviewer name, such as P1'), files: texts('the files, written as on your list') },
          ['reviewer', 'files'],
          'files of your list that you read in full',
        ),
      },
      ['run'],
    ),
  },
  {
    name: 'review_delete',
    description: 'Deletes a closed run of /adversarial-review for good. Only after the person said yes to deleting this very run.',
    inputSchema: object({ cwd: CWD, run: RUN }, ['run']),
  },
]

const JOBS: Readonly<Record<ToolName, Job>> = {
  review_start: ['tool', 'start'],
  review_target: ['tool', 'target'],
  review_run: ['tool', 'run'],
  review_note: ['tool', 'note'],
  review_delete: ['tool', 'delete'],
}

/** What a tool has the program do. */
export const jobOf = (name: ToolName): Job => JOBS[name]

/** What the host puts beside a tool's own arguments. */
const HOSTS = new Set(['tool', 'tool_use_id', 'agentId', 'consent'])

/** A folder Claude names, from `root` when it is relative; what is no text is left for the program to refuse. */
const placed = (folder: unknown, root: string): unknown =>
  typeof folder !== 'string' || /^(?:[\\/]|[A-Za-z]:[\\/])/.test(folder) ? folder : `${root.replace(/[\\/]$/, '')}/${folder}`

/**
 * What the program is given for a call: all of the tool's own arguments, so that
 * one it does not know is refused and not lost, and the session's folder where
 * the call names none.
 */
export const givenBy = (call: Readonly<Record<string, unknown>>, cwd: string): Record<string, unknown> => ({
  ...Object.fromEntries(Object.entries(call).filter(([key]) => !HOSTS.has(key))),
  cwd: placed(call.cwd ?? cwd, cwd),
})
