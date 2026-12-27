import { expect, test } from 'claude-code/testing'

import {
  buildRun,
  choiceLabel,
  clip,
  configFiles,
  describeRun,
  excerpt,
  filterFindings,
  mainCheckout,
  rule,
  isRunId,
  runIds,
  runWhen,
  severityText,
  statusText,
  stepSelection,
} from './summary'

const RUN = JSON.stringify({ run_id: 'r1', state: 'running', review: 'blind', mode: 'base', variant: 'generic' })

function line(id: string, severity: string, status = 'open'): string {
  return JSON.stringify({ id, severity, status, summary: 's', failure_scenario: 'f', verdict: 'confirmed' })
}

test('refuted findings stay out of every count', () => {
  // `invalid` means a verifier refuted it; counting it would overstate the review.
  const view = buildRun(RUN, [line('F1', 'high'), line('F2', 'high', 'invalid'), line('F3', 'low')].join('\n'))
  expect(view.counts).toEqual({ high: 1, medium: 0, low: 1 })
})

test('a cut-off last line is dropped and the rest survives', () => {
  // A reviewer interrupted mid-write must not blank the pane.
  const view = buildRun(RUN, line('F1', 'medium') + '\n{"id": "F2", "seve')
  expect(view.findings).toHaveLength(1)
})

test('a damaged line is counted, and the rest survives', () => {
  // Leaving it out without a word would hide a finding, and refusing to draw
  // would hide them all.
  const damaged = buildRun(RUN, '{"id": "F1", "seve\n' + line('F2', 'low'))
  expect([damaged.findings.length, damaged.unreadable]).toEqual([1, 1])
  // A last line that is complete is damaged too, not cut short.
  const last = buildRun(RUN, line('F1', 'low') + '\n{"id": "\\d"}\n')
  expect([last.findings.length, last.unreadable]).toEqual([1, 1])
  expect(buildRun(RUN, line('F1', 'low') + '\n{"id": "F2", "seve').unreadable).toBe(0)
})

test('findings of one severity are in number order', () => {
  const view = buildRun(RUN, ['P1-F10', 'P1-F2', 'P1-F1'].map(id => line(id, 'low')).join('\n'))
  expect(view.findings.map(f => f.id)).toEqual(['P1-F1', 'P1-F2', 'P1-F10'])
})

test('a review of existing code outside git reads like any other', () => {
  // Its run id has no commit and its ids carry a part; neither may keep the
  // pane from showing the run or from deleting it once closed.
  const id = '20261222T230000Z-nogit'
  const run = JSON.stringify({ run_id: id, state: 'complete', target: 'path', paths: ['src'], base_commit: '', scope: 'src' })
  const view = buildRun(run, line('P1-D2-F1', 'high'))
  expect(view.findings[0]?.id).toBe('P1-D2-F1')
  expect(view.target).toBe('path')
  expect(buildRun(RUN, '').target).toBe('change')
  expect(runIds([id], 8)).toEqual([id])
  expect(isRunId(view.runId)).toBe(true)
})

test('findings are ordered most severe first', () => {
  const view = buildRun(RUN, [line('F1', 'low'), line('F2', 'high')].join('\n'))
  expect(view.findings[0]?.id).toBe('F2')
})

test('the status line names the counts and the state', () => {
  const view = buildRun(RUN, [line('F1', 'high'), line('F2', 'low')].join('\n'))
  expect(statusText(view)).toBe('review: 1H 0M 1L · running')
})

test('a clipped label never exceeds the pane width', () => {
  // Labels wider than the pane body wrap and break the list into pieces.
  expect(clip('abcdefghij', 6)).toBe('abcde…')
  expect(clip('abc', 6)).toBe('abc')
})

const FINDINGS = buildRun(RUN, [line('F1', 'high'), line('F2', 'medium'), line('F3', 'low')].join('\n')).findings

test('a severity filter keeps only that severity, and null keeps all', () => {
  expect(filterFindings(FINDINGS, 'medium').map(f => f.id)).toEqual(['F2'])
  expect(filterFindings(FINDINGS, null)).toHaveLength(3)
})

test('stepping stays at the ends and starts sensibly from nothing', () => {
  expect(stepSelection(FINDINGS, 'F1', -1)).toBe('F1')
  expect(stepSelection(FINDINGS, 'F3', 1)).toBe('F3')
  expect(stepSelection(FINDINGS, 'F1', 1)).toBe('F2')
  expect(stepSelection(FINDINGS, null, 1)).toBe('F1')
  expect(stepSelection(FINDINGS, 'gone', -1)).toBe('F3')
  expect(stepSelection([], null, 1)).toBe(null)
})

// The pane must label the folders that the review skill's layers would: the most
// specific file wins, the person's own file sits between the repository's
// and the shipped defaults, and the defaults are found beside the skill in
// the plugin, never at a path outside it that a plugin install lacks.
test('a setting is looked for from the most specific config file to the shipped defaults', () => {
  expect(configFiles('/r', '/u', '/p')).toEqual([
    '/r/.claude/adversarial-review.local.toml',
    '/r/.claude/adversarial-review.toml',
    '/u/.claude/adversarial-review.toml',
    '/p/skills/adversarial-review/config.toml',
  ])
  expect(configFiles('/r', undefined, '/p')).toEqual([
    '/r/.claude/adversarial-review.local.toml',
    '/r/.claude/adversarial-review.toml',
    '/p/skills/adversarial-review/config.toml',
  ])
})

test('in a linked worktree the main checkout’s personal file counts below its own', () => {
  expect(mainCheckout('/r/.git/worktrees/w\n/r/.git\n')).toBe('/r')
  expect(mainCheckout('C:/r/.git/worktrees/w\r\nC:/r/.git\r\n')).toBe('C:/r')
  // The main checkout itself, a bare repository, and none.
  for (const printed of ['.git\n.git\n', '/r.git/worktrees/w\n/r.git\n', '']) expect(mainCheckout(printed)).toBe('')
  expect(configFiles('/w', undefined, '/p', '/r').slice(0, 3)).toEqual([
    '/w/.claude/adversarial-review.local.toml',
    '/r/.claude/adversarial-review.local.toml',
    '/w/.claude/adversarial-review.toml',
  ])
})

// Files on Windows often end their lines so, and the pane would draw it.
test('an excerpt has no line ends of Windows in it', () => {
  expect(excerpt('a\r\nb\r\nc\r\n', 2, 1)).toEqual({ before: 'a', cited: 'b', after: 'c', startLine: 1 })
})

test('an excerpt is centered on the line and clipped to the file', () => {
  const text = Array.from({ length: 20 }, (_, i) => `l${i + 1}`).join('\n')
  expect(excerpt(text, 10, 2)).toEqual({ before: 'l8\nl9', cited: 'l10', after: 'l11\nl12', startLine: 8 })
  expect(excerpt(text, 1, 2)).toEqual({ before: '', cited: 'l1', after: 'l2\nl3', startLine: 1 })
  expect(excerpt(text, 20, 2)).toEqual({ before: 'l18\nl19', cited: 'l20', after: '', startLine: 18 })
  expect(excerpt(text, 0)).toBe(null)
  expect(excerpt(text, 21)).toBe(null)
})

test('run ids are listed newest first and other names are ignored', () => {
  const names = ['current', '20261008T164026Z-620db48', '20261009T010000Z-abc1234', 'notes.txt']
  expect(runIds(names, 5)).toEqual(['20261009T010000Z-abc1234', '20261008T164026Z-620db48'])
  expect(runIds(names, 1)).toHaveLength(1)
})

test('checks recorded so far are counted', () => {
  const checks = '{"name":"a","covered":"x"}\n{"name":"b","covered":"y"}\n'
  expect(buildRun(RUN, '', checks).checks).toBe(2)
})

const SAID = JSON.stringify({ says: 'ready_after', after: ['F1'], why: 'It loses data.' })
const GAP = JSON.stringify({ what: 'a reinstall', kind: 'could_not_run', why: 'no Windows' })
const DONE = JSON.stringify({ run_id: 'r1', state: 'complete' })

test('a run says what its reviewer concluded, and not before it is over', () => {
  // The rule itself is held to the program's by the cases both read.
  const view = buildRun(DONE, line('F1', 'high', 'fixed'), '', '', { gaps: GAP, conclusions: SAID })
  expect(view.conclusion).toBe('Ready after F1 (fixed)')
  expect(view.reasons).toEqual(['It loses data.'])
  expect(view.gaps).toEqual([{ what: 'N1 a reinstall', why: 'could not be run: no Windows' }])
  const running = buildRun(RUN, line('F1', 'high'), '', '', { gaps: GAP, conclusions: SAID })
  expect([running.conclusion, running.reasons, running.gaps.length]).toEqual(['', [], 1])
})

test('a run says what reviewed it and who asked', () => {
  const of = (more: object) => buildRun(JSON.stringify({ run_id: 'r1', state: 'complete', reviewer_model: 'opus', ...more }), '').reviewer
  expect(of({ reviewer_effort: 'max', started_by: 'person' })).toBe('opus at max effort')
  expect(of({ reviewer_effort: 'high', profile: 'plan', started_by: 'session' })).toBe('opus at high effort · plan · started by a session')
  // The second of two is asked what the first is, by whatever profile.
  expect(of({ profile: 'quick', asked_as: 'data' })).toBe('opus · quick, asked as data')
  expect(of({ asked_as: 'data' })).toBe('opus · none, asked as data')
  expect(of({ profile: 'data', asked_as: '' })).toBe('opus · data, asked as none')
  // One from before an effort was chosen.
  expect(of({})).toBe('opus')
  expect(buildRun(RUN, '').reviewer).toBe('')
})

test('a worktree that moved on is told in the words of the run', () => {
  const run = (exact: unknown) => JSON.stringify({ ...JSON.parse(DONE), exact })
  expect(buildRun(run({ moved_on: 'The worktree has moved on since: a.' }), '').movedOn).toBe('The worktree has moved on since: a.')
  expect(buildRun(run({ kind: 'staged' }), '').movedOn).toBe('')
  expect(buildRun(run('x'), '').movedOn).toBe('')
  expect(buildRun(DONE, '').movedOn).toBe('')
})

test('nothing is said of a conclusion for a run from before', () => {
  // It would read as if its reviewer had been asked and kept silent.
  expect(buildRun(DONE, '').conclusion).toBe('')
  expect(buildRun(DONE, '', '', '', { gaps: null, conclusions: null }).conclusion).toBe('')
  expect(buildRun(DONE, '', '', '', { gaps: '', conclusions: '' }).conclusion).toBe('No conclusion: the reviewer gave none')
})

test('a conclusion that cannot be read is not passed over', () => {
  // The one before it may have said the opposite.
  const view = buildRun(DONE, '', '', '', { gaps: '{"what": 1}\n', conclusions: `${SAID}\n{"says": "fine"}\n` })
  expect(view.conclusion).toBe('conclusions.jsonl could not be read')
  expect(view.gaps).toEqual([{ what: 'not_checked.jsonl', why: 'could not be read in part' }])
})

test('a deep review from before its reviewers were named has no conclusion', () => {
  const run = JSON.stringify({ run_id: 'r1', state: 'complete', mode: 'deep' })
  expect(buildRun(run, '', '', '', { gaps: '', conclusions: '' }).conclusion).toBe('')
})

test('each of several reviewers gives its reason, and one that failed is a gap', () => {
  const reviewers = [{ id: 'D1', dimension: 'test-gaps' }, { id: 'D2', dimension: 'public-interface', failed: true }]
  const run = JSON.stringify({ run_id: 'r1', state: 'complete', dimension_reviewers: reviewers })
  const said = JSON.stringify({ reviewer: 'D1', says: 'not_yet', why: 'No test runs.' })
  const view = buildRun(run, '', '', '', { gaps: '', conclusions: said })
  expect(view.conclusion).toBe('No conclusion for the whole: D2 did not finish')
  expect(view.reasons).toEqual(['D1: not yet. No test runs.'])
  expect(view.gaps).toEqual([{ what: 'public-interface', why: 'its reviewer (D2) did not finish' }])
})

test('a gap has an ID, and what somebody did about it', () => {
  const gaps = ['a', 'b'].map(what => JSON.stringify({ what, kind: 'left_out', why: 'w' })).join('\n')
  const followed = ['first', 'last'].map(resolution => JSON.stringify({ gap: 'N2', resolution })).join('\n')
  const view = buildRun(DONE, '', '', '', { gaps: `${gaps}\n`, conclusions: '', followed: `${followed}\n` })
  expect(view.gaps).toEqual([
    { what: 'N1 a', why: 'left out: w' },
    { what: 'N2 b', why: 'left out: w', followedUp: 'last' },
  ])
  // A line that cannot be read keeps its place.
  const odd = buildRun(DONE, '', '', '', { gaps: `odd\n${gaps}\n`, conclusions: '' })
  expect(odd.gaps.map(gap => gap.what)).toEqual(['N2 a', 'N3 b', 'not_checked.jsonl'])
})

test('a defect older than the change is listed last and counted apart', () => {
  const older = JSON.stringify({ ...JSON.parse(line('F1', 'high', 'open')), older: true })
  const view = buildRun(DONE, `${older}\n${line('F2', 'low', 'open')}\n`)
  expect(view.counts).toEqual({ high: 0, medium: 0, low: 1 })
  expect(view.older).toBe(1)
  expect(view.findings.map(f => f.id)).toEqual(['F2', 'F1'])
  expect(filterFindings(view.findings, 'high')).toEqual([])
  expect(filterFindings(view.findings, null).length).toBe(2)
})

test('a finding has both severities, and what settled it', () => {
  const settled = { ...JSON.parse(line('F1', 'high', 'fixed')), own_severity: 'low', resolution: 'a guard', settled_command: 'npm test', settled_showed: 'ok' }
  const run = JSON.stringify({ run_id: 'r1', state: 'complete', marks_verified: true })
  const view = buildRun(run, JSON.stringify(settled))
  expect(view.findings[0]).toMatchObject({ severity: 'high', ownSeverity: 'low', resolution: 'a guard', settledCommand: 'npm test', settledShowed: 'ok', isUnverified: true })
  expect(view.counts.high).toBe(1)
  // Nobody was to verify it, or somebody did, or may yet.
  const verified = JSON.stringify({ ...settled, verified: true })
  expect(buildRun(run, verified).findings[0]?.isUnverified).toBe(false)
  expect(buildRun(DONE, JSON.stringify(settled)).findings[0]?.isUnverified).toBe(false)
  const running = JSON.stringify({ run_id: 'r1', state: 'running', marks_verified: true })
  expect(buildRun(running, JSON.stringify(settled)).findings[0]?.isUnverified).toBe(false)
  expect(severityText(view.findings[0]!)).toBe('high, rated low since')
  expect(severityText(buildRun(RUN, line('F1', 'low')).findings[0]!)).toBe('low')
})

test('a divider is at least one cell and as wide as asked', () => {
  expect(rule(5)).toBe('─────')
  expect(rule(0)).toBe('─')
})

test('evidence and other places are read when present and default to none', () => {
  const rich = JSON.stringify({
    id: 'F9', severity: 'low', status: 'open', summary: 's', failure_scenario: 'f', verdict: 'confirmed',
    evidence: 'ran it', also_at: ['a.py:3 - same', 7, 'b.py:9 - too'],
  })
  const view = buildRun(RUN, rich)
  expect(view.findings[0]?.evidence).toBe('ran it')
  // A non-string entry is dropped rather than shown as junk.
  expect(view.findings[0]?.alsoAt).toEqual(['a.py:3 - same', 'b.py:9 - too'])
  const old = buildRun(RUN, line('F1', 'low'))
  expect(old.findings[0]?.evidence).toBe('')
  expect(old.findings[0]?.alsoAt).toEqual([])
})

test('a run is dated from its id, and an id without a timestamp is left alone', () => {
  expect(runWhen('20261009T031100Z-c2a99427')).toMatch(/^[A-Z][a-z]{2} \d{1,2}, \d{1,2}:\d{2} (AM|PM)$/)
  expect(runWhen('scratch')).toBe('scratch')
})

test('a run is described by its goal, else its scope, else its kind', () => {
  const id = '20261009T031100Z-c2a99427'
  const none = ''
  const goal = JSON.stringify({ state: 'complete', goal: 'Fix  the\ngate', scope: 'branch x', review: 'blind' })
  expect(describeRun(id, goal, none).text).toBe('Fix the gate')
  expect(describeRun(id, JSON.stringify({ state: 'complete', scope: 'branch x' }), none).text).toBe('branch x')
  expect(describeRun(id, JSON.stringify({ state: 'complete', review: 'blind' }), none).text).toBe('blind')
})

test('where a run stands comes from its state and its findings', () => {
  const id = '20261009T031100Z-c2a99427'
  const done = JSON.stringify({ state: 'complete' })
  expect(describeRun(id, JSON.stringify({ state: 'running' }), line('a', 'low')).standing).toBe('running')
  expect(describeRun(id, done, `${line('a', 'low')}\n${line('b', 'high', 'fixed')}`).standing).toBe('1 open')
  expect(describeRun(id, done, line('a', 'low', 'deferred')).standing).toBe('deferred')
  expect(describeRun(id, done, `${line('a', 'low', 'fixed')}\n${line('b', 'low', 'invalid')}`).standing).toBe('resolved')
})

test('a chooser row fits its width, giving up the goal before the date and state', () => {
  const run = { id: 'x', when: 'Oct 9, 3:11 AM', standing: '1 open', text: 'A long goal that goes on and on', worktree: '' }
  for (const width of [12, 20, 30, 50, 90]) {
    expect(choiceLabel(run, width, true).length <= width).toBe(true)
  }
  expect(choiceLabel(run, 90, false)).toBe('Oct 9, 3:11 AM · 1 open · A long goal that goes on and on')
  expect(choiceLabel(run, 24, false)).toBe('Oct 9, 3:11 AM · 1 open')
  expect(choiceLabel({ ...run, worktree: 'feature' }, 90, false)).toBe('Oct 9, 3:11 AM · feature · 1 open · A long goal that goes on and on')
})

test('a run is closed only when its run.json carries the marker', () => {
  const closed = JSON.stringify({ run_id: 'r1', state: 'complete', closed: { at: 'x', by: 'agent', note: '' } })
  expect(buildRun(closed, '').closed).toBe(true)
  expect(buildRun(RUN, '').closed).toBe(false)
  expect(buildRun(JSON.stringify({ run_id: 'r1', closed: true }), '').closed).toBe(false)
})

test('a closed run is listed as closed whatever its findings say', () => {
  const id = '20261009T031100Z-c2a99427'
  const closed = JSON.stringify({ state: 'complete', closed: { at: 'x', by: 'agent', note: '' } })
  expect(describeRun(id, closed, line('a', 'low', 'deferred')).standing).toBe('closed')
})

// It is read from a file that agents write, and names what is deleted.
test('only a strict run id names a run', () => {
  expect(isRunId('20261009T031100Z-c2a99427')).toBe(true)
  for (const id of ['', '..', 'current', '../20261009T031100Z-c2a99427', '20261009T031100Z-c2a99427/x', '/etc']) {
    expect(isRunId(id)).toBe(false)
  }
})
