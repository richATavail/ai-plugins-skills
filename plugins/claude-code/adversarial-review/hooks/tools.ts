/**
 * The tools the plugin gives Claude, in place of shell commands: no path and no
 * finding's text is then read by a shell, which differ between systems. The
 * program checks what it is given and words the refusals, so these only say what
 * there is to ask for.
 */
import type { Job } from './program.ts'

/** The tools' names; Claude calls one as `mcp__adversarial-review__<name>`. */
export type ToolName = 'review_target' | 'review_run' | 'review_note' | 'review_delete'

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

const CODE = {
  paths: texts("what the person picked: files and folders, from the folder the session started in"),
  exclude: texts('what the person excluded, from the same'),
  keep: texts('flagged folders that are to be reviewed, from the root'),
  leave_out: list(
    object({ path: text('the folder, from the root'), reason: text('why, for the report') }, ['path', 'reason']),
    'folders you leave out: dependencies, build output, generated code',
  ),
  parts: list(
    object({ id: text('P1, P2 and so on'), paths: texts('files and folders, from the root; the nearest one decides') }, ['id', 'paths']),
    'what each reviewer reads',
  ),
}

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

/** The tools, as Claude reads of them. */
export const TOOLS: readonly Tool[] = [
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
      'The runs of /adversarial-review. start begins one and gives its folder, and for a change the diff command; finish ends one and gives ' +
      'the report, the conclusion, what was not checked, counts and high findings; list and find say where runs stand, and what in one cannot be read; set records what became of findings; verdicts records what ' +
      'verifiers made of them; close marks a run whose findings are all dealt with; reopen undoes that. Never edit a run’s files yourself.',
    inputSchema: object(
      {
        action: oneOf(['start', 'finish', 'list', 'find', 'set', 'verdicts', 'close', 'reopen'], 'what to do'),
        cwd: CWD,
        run: text('finish, find, set, verdicts, close, reopen: the run’s folder, a file in it such as report.html, or its ID'),
        change: object(
          {
            scope: oneOf(['branch', 'uncommitted'], 'all since the branch left base, or only what is not committed'),
            base: text('branch: the branch to compare with'),
            unit: text('the only file or folder whose changes count, from the root'),
            dimensions: texts('deep only: the names of the dimensions that are run, in order; their reviewers are D1, D2 and so on'),
          },
          ['scope'],
          'start: the change to review; or give code',
        ),
        code: object(
          {
            ...CODE,
            scope: text('the scope that divide gave for what the person confirmed'),
            dimensions: { type: 'integer', description: 'deep only: how many dimensions, each with a reviewer for every part' },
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
            reviewer_model: text('the model’s name in the configuration'),
            described: text('what is reviewed, in one line, for the report'),
          },
          ['goal_source', 'variant', 'mode', 'reviewer_model', 'described'],
          'start: what was decided',
        ),
        failed: texts('finish: the reviewers that did not finish, such as P2, or D2 of a deep review'),
        is_failed: { type: 'boolean', description: 'finish: true when no reviewer finished' },
        status: text(
          'list: only pending, resolved, closed or unreadable runs. set: what the findings are now: fixed, invalid (its premise is wrong), deferred or open',
        ),
        findings: texts('set: the findings’ IDs, all changed or none'),
        resolution: text('set: what changed, why it is invalid, or where a deferred one went; needed for several at once'),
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
      'it made, something it did not check, files it read in full, or last its conclusion. A note that is refused was not recorded; mend what is named and send it again.',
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
