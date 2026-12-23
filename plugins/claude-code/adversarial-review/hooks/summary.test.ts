import { expect, test } from 'claude-code/testing'

import {
  buildRun,
  choiceLabel,
  clip,
  describeRun,
  editorArgv,
  editorConfigFiles,
  excerpt,
  filterFindings,
  parseEditor,
  resolveInside,
  rule,
  runDirectory,
  runIds,
  runWhen,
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
  expect(runDirectory('/r', id)).toBe(`/r/.adversarial-review/${id}`)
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

test('a finding path leads only to files inside the repository', () => {
  // The path is model output: it must not read or open anything outside root.
  expect(resolveInside('/r/repo', 'src/a.py')).toBe('/r/repo/src/a.py')
  expect(resolveInside('/r/repo', './src//a.py')).toBe('/r/repo/src/a.py')
  expect(resolveInside('/r/repo', '/r/repo/src/a.py')).toBe('/r/repo/src/a.py')
  expect(resolveInside('/r/repo', 'src/../a.py')).toBe('/r/repo/a.py')
  expect(resolveInside('/r/repo', '../etc/passwd')).toBe(null)
  expect(resolveInside('/r/repo', 'src/../../etc/passwd')).toBe(null)
  expect(resolveInside('/r/repo', '/etc/passwd')).toBe(null)
  expect(resolveInside('/r/repo', '/r/repo-other/x')).toBe(null)
  expect(resolveInside('/r/repo', '/r/repo')).toBe(null)
  expect(resolveInside('/r/repo', '')).toBe(null)
  expect(resolveInside('relative', 'a.py')).toBe(null)
})

test('each editor gets the form that opens a file at a line', () => {
  const zed = '/Applications/Zed.app/Contents/MacOS/cli'
  expect(editorArgv(zed, '/r/a.py', 42)).toEqual([zed, '/r/a.py:42'])
  expect(editorArgv(zed, '/r/a.py', 0)).toEqual([zed, '/r/a.py'])
  expect(editorArgv('idea', '/r/a.py', 42)).toEqual(['idea', '--line', '42', '/r/a.py'])
  expect(editorArgv('code', '/r/a.py', 42)).toEqual(['code', '-g', '/r/a.py:42'])
  expect(editorArgv('nvim', '/r/a.py', 42)).toEqual(['nvim', '/r/a.py'])
})

// The pane must pick the editor the review skill's layers would: the most
// specific file wins, the person's own file sits between the repository's
// and the shipped defaults, and the defaults are found beside the skill in
// the plugin, never at a path outside it that a plugin install lacks.
test('the editor is looked for from the most specific config file to the shipped defaults', () => {
  expect(editorConfigFiles('/r', '/u', '/p')).toEqual([
    '/r/.claude/adversarial-review.local.toml',
    '/r/.claude/adversarial-review.toml',
    '/u/.claude/adversarial-review.toml',
    '/p/skills/adversarial-review/config.toml',
  ])
  expect(editorConfigFiles('/r', undefined, '/p')).toEqual([
    '/r/.claude/adversarial-review.local.toml',
    '/r/.claude/adversarial-review.toml',
    '/p/skills/adversarial-review/config.toml',
  ])
})

test('the editor setting is read from a config file, and odd values are refused', () => {
  expect(parseEditor('[pane]\neditor = "idea"\n')).toBe('idea')
  expect(parseEditor('# editor = "zed"\n')).toBe(null)
  expect(parseEditor('editor = "x; rm -rf /"\n')).toBe(null)
  expect(parseEditor('nothing here')).toBe(null)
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
  const run = { id: 'x', when: 'Oct 9, 3:11 AM', standing: '1 open', text: 'A long goal that goes on and on' }
  for (const width of [12, 20, 30, 50, 90]) {
    expect(choiceLabel(run, width, true).length <= width).toBe(true)
  }
  expect(choiceLabel(run, 90, false)).toBe('Oct 9, 3:11 AM · 1 open · A long goal that goes on and on')
  expect(choiceLabel(run, 24, false)).toBe('Oct 9, 3:11 AM · 1 open')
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

test('only a strict run id under an absolute root names a folder to delete', () => {
  const id = '20261009T031100Z-c2a99427'
  expect(runDirectory('/repo', id)).toBe(`/repo/.adversarial-review/${id}`)
  expect(runDirectory('/repo/', id)).toBe(`/repo/.adversarial-review/${id}`)
  expect(runDirectory('repo', id)).toBe(null)
  expect(runDirectory('', id)).toBe(null)
  expect(runDirectory('/repo/../etc', id)).toBe(null)
  expect(runDirectory('/repo', '..')).toBe(null)
  expect(runDirectory('/repo', `../${id}`)).toBe(null)
  expect(runDirectory('/repo', `${id}/x`)).toBe(null)
  expect(runDirectory('/repo', 'current')).toBe(null)
  expect(runDirectory('/repo', '')).toBe(null)
})
