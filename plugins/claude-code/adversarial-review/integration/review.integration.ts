/**
 * Whole reviews through the real program, asked as Claude asks: by a tool's
 * name, with what its schema allows. Run with
 * `node --test integration/review.integration.ts`, after `cargo build` in
 * `adversarial-review/` at the top of the repository; `REVIEW_PROGRAM` names
 * another build.
 */
import assert from 'node:assert/strict'
import { execFile, execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'

import { partOf } from '../hooks/costs.ts'
import { argsFor } from '../hooks/handoff.ts'
import type { Asked } from '../hooks/handoff.ts'
import { programOf } from '../hooks/program.ts'
import { TOOLS, givenBy, jobOf } from '../hooks/tools.ts'
import { buildRun, quietMinutes, reviewedIn } from '../hooks/summary.ts'
import type { CommandResult } from '../types'

const BUILD =
  process.env.REVIEW_PROGRAM ??
  fileURLToPath(
    new URL(`../../../../adversarial-review/target/debug/adversarial-review${process.platform === 'win32' ? '.exe' : ''}`, import.meta.url),
  )
if (!existsSync(BUILD)) throw new Error(`There is no ${BUILD}: run \`cargo build\` in adversarial-review/ first.`)

const folders: string[] = []
after(() => folders.forEach(folder => rmSync(folder, { recursive: true, force: true })))

// Not the person's own, whose settings may be any.
const home = mkdtempSync(join(tmpdir(), 'a home '))
folders.push(home)

/** Writes what the person set for every project. */
function set(settings: string): void {
  mkdirSync(join(home, '.claude'), { recursive: true })
  writeFileSync(join(home, '.claude/adversarial-review.toml'), settings)
}

/** A repository with a committed file, and a change to it that is not. */
function project(): string {
  const root = mkdtempSync(join(tmpdir(), 'a review '))
  folders.push(root)
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', root, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false', ...args], {
      // Node's own name for it on Windows is one that git does not take.
      env: { ...process.env, GIT_CONFIG_GLOBAL: process.platform === 'win32' ? 'NUL' : '/dev/null', GIT_CONFIG_NOSYSTEM: '1' },
      stdio: ['ignore', 'pipe', 'inherit'],
    })
  mkdirSync(join(root, 'src'))
  writeFileSync(join(root, 'src/a.py'), '1\n')
  writeFileSync(join(root, 'src/b.py'), '1\n')
  git('init', '-q', '-b', 'main', '--template=')
  git('add', '-A')
  git('commit', '-q', '-m', 'x')
  writeFileSync(join(root, 'src/a.py'), '1\n2\n')

  return root
}

type Schema = { type?: string; properties?: Record<string, Schema>; required?: string[]; items?: Schema; enum?: string[] }

/** What a call says that the tool's schema does not allow; the program and the schema must agree on the names. */
function strays(schema: Schema, value: unknown, at: string): string[] {
  if (schema.enum !== undefined && !schema.enum.includes(value as string)) return [`${at} is ${String(value)}`]
  if (schema.type === 'array') return (value as unknown[]).flatMap((one, n) => strays(schema.items ?? {}, one, `${at}[${n}]`))
  if (schema.type !== 'object') return []
  const given = value as Record<string, unknown>

  return [
    ...(schema.required ?? []).filter(key => !(key in given)).map(key => `${at}.${key} is missing`),
    ...Object.entries(given).flatMap(([key, one]) => {
      const known = schema.properties?.[key]
      return known === undefined ? [`${at}.${key} is unknown`] : strays(known, one, `${at}.${key}`)
    }),
  ]
}

const program = programOf(
  (job, input) =>
    new Promise<CommandResult>((resolve, reject) => {
      const child = execFile(BUILD, [...job], { env: { ...process.env, HOME: home, USERPROFILE: home } }, (error, stdout, stderr) => {
        if (error !== null && typeof error.code !== 'number') reject(error)
        else resolve({ exitCode: error === null ? 0 : Number(error.code), stdout, stderr })
      })
      child.stdin?.end(input)
    }),
)

/** Calls one of the tools from a session in `cwd`. */
async function call(cwd: string, name: string, input: Record<string, unknown>): Promise<any> {
  const tool = TOOLS.find(one => one.name === name)
  assert.ok(tool)
  assert.deepEqual(strays(tool.inputSchema as Schema, input, name), [])

  return program(jobOf(tool.name), givenBy({ tool: name, tool_use_id: 't', ...input }, cwd))
}

const finding = (id: string, severity: string) => ({
  id,
  severity,
  dimension: 'test-gaps',
  file: 'src/a.py',
  line: 2,
  summary: `${id}: it's "so" <b> $(x) é`,
  failure_scenario: 'one\ntwo',
  evidence: 'read it',
  also_at: ['src/b.py:1 - the same'],
  verdict: 'confirmed',
  status: 'open',
})
const choices = { goal_source: 'none', variant: 'generic', mode: 'base', reviewer_model: 'fable', described: 'uncommitted changes' }

test('a change is reviewed, its findings settled, and the run closed and deleted', async () => {
  const cwd = join(project(), 'src')
  const begun = await call(cwd, 'review_run', { action: 'start', change: { scope: 'uncommitted' }, choices })
  const { run } = begun
  assert.match(begun.diff_command, /^git diff [0-9a-f]{40} -- /)
  await call(cwd, 'review_note', { run, finding: finding('F1', 'high') })
  await call(cwd, 'review_note', { run, finding: finding('F2', 'low') })
  await call(cwd, 'review_note', { run, check: { name: 'test-gaps', covered: 'all of a.py' } })
  const gap = { what: 'a reinstall', kind: 'could_not_run', why: 'no Windows' }
  await call(cwd, 'review_note', { run, not_checked: gap })
  await assert.rejects(call(cwd, 'review_note', { run, conclusion: { says: 'ready', why: 'fine' } }), /F1.*high/)
  await call(cwd, 'review_note', { run, conclusion: { says: 'ready_after', after: ['F1'], why: 'It loses data.' } })
  await assert.rejects(call(cwd, 'review_note', { run, finding: finding('F2', 'low') }), /F2.*taken/)
  const verdicts = [{ id: 'F2', refuted: true, verdict: 'plausible', reason: 'no' }]
  await call(cwd, 'review_run', { action: 'verdicts', run, verdicts })
  const ended = await call(cwd, 'review_run', { action: 'finish', run })
  assert.deepEqual(ended.counts, { high: 1, medium: 0, low: 0 })
  assert.deepEqual([ended.conclusion.words, ended.not_checked], ['ready after F1 (open)', [{ id: 'N1', ...gap }]])
  assert.deepEqual(ended.high, [{ id: 'F1', summary: finding('F1', 'high').summary }])
  assert.match(readFileSync(fileURLToPath(ended.report), 'utf8'), /it&#x27;s &quot;so&quot; &lt;b&gt; \$\(x\) é/)

  const [listed] = (await call(cwd, 'review_run', { action: 'list', status: 'pending' })).runs
  await assert.rejects(call(cwd, 'review_run', { action: 'close', run: listed.id, by: 'agent' }), /F1/)
  await call(cwd, 'review_run', { action: 'set', run: listed.id, findings: ['F1'], status: 'fixed', resolution: 'done', severity: 'low', command: 'npm test', showed: 'ok' })
  await assert.rejects(call(cwd, 'review_delete', { run: listed.id }), /closed/)
  await call(cwd, 'review_run', { action: 'close', run: listed.id, by: 'agent', note: 'abc' })
  await call(cwd, 'review_run', { action: 'reopen', run: listed.id })
  await call(cwd, 'review_run', { action: 'close', run: listed.id, by: 'person' })
  assert.equal((await call(cwd, 'review_run', { action: 'find', run: ended.report ? run : '' })).status, 'closed')
  await call(cwd, 'review_delete', { run: listed.id })
  assert.equal(existsSync(run), false)
})

test('a session that may takes a review from its start to its close, asked nothing', async () => {
  const cwd = project()
  const asked = { change: { scope: 'uncommitted' }, goal: 'it adds up', described: 'the change' }
  await assert.rejects(call(cwd, 'review_start', asked), /ask the person/)
  set('[agents]\nmay_start = true\nefforts = ["medium"]\n')
  await assert.rejects(call(cwd, 'review_start', asked), /may not use high/)
  const begun = await call(cwd, 'review_start', { ...asked, model: 'opus', effort: 'medium' })
  const [agent] = begun.agents
  assert.deepEqual([begun.costs, agent.model, agent.effort], ['1 agent: opus at medium effort', 'opus', 'medium'])
  // What the reviewer is sent leads it to all it needs.
  const [, brief = ''] = /`([^`]+)`/.exec(agent.prompt) ?? []
  const text = readFileSync(brief, 'utf8')
  assert.ok(text.includes('it adds up') && text.includes(begun.run) && !text.includes('{{'))
  const { run } = begun
  await call(cwd, 'review_note', { run, finding: finding('F1', 'high') })
  await call(cwd, 'review_note', { run, conclusion: { says: 'ready_after', after: ['F1'], why: 'It loses data.' } })
  const ended = await call(cwd, 'review_run', { action: 'finish', run })
  assert.equal(ended.conclusion.words, 'ready after F1 (open)')
  await call(cwd, 'review_run', { action: 'set', run, findings: ['F1'], status: 'fixed', resolution: 'a guard' })
  assert.equal((await call(cwd, 'review_run', { action: 'close', run, by: 'agent', note: 'abc' })).status, 'closed')
  set('')
})

test('what another worktree has staged is reviewed from a copy, whatever the writer does meanwhile', async () => {
  const root = project()
  const git = (...args: string[]) =>
    execFileSync('git', args, { env: { ...process.env, GIT_CONFIG_GLOBAL: process.platform === 'win32' ? 'NUL' : '/dev/null', GIT_CONFIG_NOSYSTEM: '1' }, encoding: 'utf8' })
  const holder = mkdtempSync(join(tmpdir(), 'a worktree '))
  folders.push(holder)
  const cwd = join(holder, 'w')
  git('-C', root, 'worktree', 'add', '-q', '-b', 'w', cwd)
  writeFileSync(join(cwd, 'src/a.py'), 'staged\n')
  git('-C', cwd, 'add', '-A')
  writeFileSync(join(cwd, 'src/a.py'), 'live\n')
  set('[agents]\nmay_start = true\n')
  const begun = await call(root, 'review_start', { cwd, change: { scope: 'staged' }, described: 'the piece' })
  const { run, copy, tree } = begun
  assert.equal(readFileSync(join(copy, 'src/a.py'), 'utf8').trim(), 'staged')
  assert.ok(readFileSync(join(run, 'brief.md'), 'utf8').includes(copy))
  assert.ok(readFileSync(join(run, 'change.patch'), 'utf8').includes('+staged'))
  assert.match(begun.access, /additionalDirectories/)

  writeFileSync(join(cwd, 'fix.patch'), '--- a/src/b.py\n+++ b/src/b.py\n@@ -1 +1 @@\n-1\n+2\n')
  const next = await call(root, 'review_start', { cwd, change: { scope: 'patch', patch: 'fix.patch', base: tree }, described: 'the next' })
  assert.equal(readFileSync(join(next.copy, 'src/a.py'), 'utf8').trim(), 'staged')
  assert.ok(!readFileSync(join(next.run, 'change.patch'), 'utf8').includes('staged'))

  git('-C', cwd, 'add', 'src/a.py')
  await call(root, 'review_note', { run, check: { name: 'test-gaps', covered: 'all' } })
  const ended = await call(root, 'review_run', { action: 'finish', run })
  assert.deepEqual([ended.moved_on.files, ended.moved_on.in_change], [['src/a.py'], 1])
  assert.equal(buildRun(readFileSync(join(run, 'run.json'), 'utf8'), '').movedOn, ended.moved_on.words)
  await call(root, 'review_run', { action: 'close', run, by: 'agent' })
  assert.equal(existsSync(copy), false)
  assert.equal(existsSync(next.copy), true)
  set('')
})

test('the reviews of two worktrees are kept together, and outlive one of them', async () => {
  const main = project()
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', main, ...args], { env: { ...process.env, GIT_CONFIG_GLOBAL: process.platform === 'win32' ? 'NUL' : '/dev/null', GIT_CONFIG_NOSYSTEM: '1' } })
  const holder = mkdtempSync(join(tmpdir(), 'a worktree '))
  folders.push(holder)
  const w = join(holder, 'w')
  git('worktree', 'add', '-q', '-b', 'feature', w)
  writeFileSync(join(w, 'src/b.py'), '2\n')
  set('[agents]\nmay_start = true\n[runs]\nplace = "main"\n')
  const runs = await Promise.all([main, w].map(cwd => call(main, 'review_start', { cwd, change: { scope: 'uncommitted' }, described: 'it' })))
  const [own, other] = runs
  const where = (await program(['plugin', 'where'], { cwd: main })) as { folders: string[]; worktrees: string[] }
  // The pane has the same rule for whose a run is as the program.
  for (const [begun, name] of [[own, 'main'], [other, 'feature']] as const) {
    const above = begun.run.slice(0, begun.run.indexOf('/.adversarial-review/'))
    assert.equal(`${above}/.adversarial-review`, where.folders[0])
    const of = reviewedIn(readFileSync(join(begun.run, 'run.json'), 'utf8'), above, where.worktrees)
    assert.deepEqual([of.root, of.worktree], [begun.root, name])
    assert.equal((await call(w, 'review_run', { action: 'find', run: begun.run })).root, of.root)
  }
  git('worktree', 'remove', '--force', w)
  await call(main, 'review_note', { run: other.run, finding: finding('F1', 'low') })
  await call(main, 'review_run', { action: 'finish', run: other.run })
  const told = await call(main, 'review_run', { action: 'find', run: other.run })
  assert.deepEqual([told.is_worktree_gone, told.root, told.branch], [true, own.root, 'feature'])
  set('')
})

test('what the reviewer used is priced, for the session and the pane alike', async () => {
  const cwd = project()
  const begun = await call(cwd, 'review_run', { action: 'start', change: { scope: 'uncommitted' }, choices })
  const { run } = begun
  // What the plugin goes by is what the program tells the session to launch.
  const part = partOf(begun.agents[0].prompt)
  assert.deepEqual(part, { run, role: 'reviewer' })
  await program(['plugin', 'used'], { ...part, agent: 'a1', model: 'claude-opus-5-6', input: 38, cache_write: 207051, cache_read: 2465439, output: 30883, ms: 359000 })
  await call(cwd, 'review_note', { run, check: { name: 'test-gaps', covered: 'all' } })
  const { cost } = await call(cwd, 'review_run', { action: 'finish', run })
  assert.deepEqual([cost.words, cost.is_whole], ['$2.15 at list prices', true])
  const { costs } = (await program(['plugin', 'where'], { cwd })) as { costs: Record<string, string> }
  assert.ok(costs[run]?.startsWith('$2.15 at list prices · '), JSON.stringify(costs))
})

test('existing code is measured, divided, and read by two reviewers', async () => {
  const cwd = project()
  const code = { paths: ['src'], exclude: [], keep: [], leave_out: [{ path: 'src/b.py', reason: 'made' }] }
  const measured = await call(cwd, 'review_target', { action: 'measure', code: { paths: ['src'] } })
  assert.deepEqual(measured.total, { files: 2, lines: 3 })
  assert.equal((await call(cwd, 'review_target', { action: 'measure', code })).total.files, 1)
  const parts = [{ id: 'P1', paths: ['src/a.py'] }, { id: 'P2', paths: ['src/b.py'] }]
  const { scope } = await call(cwd, 'review_target', { action: 'divide', code: { paths: ['src'], parts } })
  const { run } = await call(cwd, 'review_run', {
    action: 'start',
    code: { paths: ['src'], parts, scope },
    choices: { ...choices, goal: 'it adds up', goal_source: 'argument' },
  })
  await Promise.all(
    [['P1', 'src/a.py'], ['P2', 'src/b.py']].flatMap(([reviewer, file]) => [
      call(cwd, 'review_note', { run, finding: finding(`${reviewer}-F1`, 'medium') }),
      call(cwd, 'review_note', { run, read: { reviewer, files: [file] } }),
    ]),
  )
  const ended = await call(cwd, 'review_run', { action: 'finish', run, failed: ['P2'], is_failed: false })
  assert.deepEqual([ended.counts.medium, ended.coverage], [2, { files_read_in_full: 1, files: 2 }])
})

test('what is set is told, for the questions the skill asks', async () => {
  const { settings, efforts } = await call(project(), 'review_run', { action: 'settings' })
  assert.deepEqual([settings.defaults.reviewer_model, settings.defaults.reviewer_effort], ['opus', 'high'])
  assert.ok(efforts.includes(settings.defaults.verifier_effort))
})

test('a deep review of a change names its reviewers, and whose work is missing', async () => {
  const cwd = project()
  const change = { scope: 'uncommitted', dimensions: ['test-gaps', 'public-interface'] }
  const { run } = await call(cwd, 'review_run', { action: 'start', change, choices: { ...choices, mode: 'deep' } })
  await call(cwd, 'review_note', { run, finding: finding('D1-F1', 'medium') })
  await call(cwd, 'review_note', { run, conclusion: { reviewer: 'D1', says: 'ready', why: 'fine' } })
  const ended = await call(cwd, 'review_run', { action: 'finish', run, failed: ['D2'] })
  assert.deepEqual(ended.conclusion.missing, ['D2'])
  assert.match(readFileSync(fileURLToPath(ended.report), 'utf8'), /confirmed · not verified · open/)
})

// The pane reads the files itself, and must not say otherwise than the report.
test('the pane and the program put conclusions together alike', () => {
  const cases = JSON.parse(readFileSync(new URL('../../../../contract/adversarial-review/conclusions.json', import.meta.url), 'utf8')) as {
    case: string
    reviewers: string[]
    failed: string[]
    findings: [string, string, string, string?][]
    given: [string, string, string[]][]
    title: string
  }[]
  const lines = (all: unknown[]) => all.map(one => `${JSON.stringify(one)}\n`).join('')
  assert.ok(cases.length > 8)
  for (const { case: name, reviewers, failed, findings, given, title } of cases) {
    const named = reviewers.filter(id => id !== '').map(id => ({ id, dimension: 'd', files: 'parts/P1.txt', failed: failed.includes(id) }))
    // Those of existing code are P1 and so on, those of a change D1.
    const who = named[0]?.id.startsWith('P') ? { reviewers: named } : named.length > 0 ? { mode: 'deep', dimension_reviewers: named } : {}
    const view = buildRun(
      JSON.stringify({ run_id: 'r', state: 'complete', ...who }),
      lines(findings.map(([id, severity, status, older]) => ({ id, severity, status, older: older === 'older' }))),
      '',
      '',
      { gaps: '', conclusions: lines(given.map(([reviewer, says, after]) => ({ reviewer, says, after, why: 'w' }))) },
    )
    assert.equal(view.conclusion, title, name)
  }
})

test('the pane and the program wait alike for a silent reviewer', () => {
  const cases = JSON.parse(readFileSync(new URL('../../../../contract/adversarial-review/quiet.json', import.meta.url), 'utf8')) as {
    case: string
    run: object
    minutes: number
  }[]
  assert.ok(cases.length > 5)
  for (const { case: name, run, minutes } of cases) assert.equal(quietMinutes(JSON.stringify(run)), minutes, name)
  // The program refuses this one, and the pane shows what it can.
  assert.equal(quietMinutes('{"exact": null}'), 10)
})

/** Every JSON example of a call in the text that Claude acts on. */
function examples(): { file: string; input: Record<string, unknown> }[] {
  return ['adversarial-review/SKILL.md', 'adversarial-review/path-review.md', 'adversarial-review/reviewer-brief.md', 'adversarial-review-resolve/SKILL.md'].flatMap(
    file => {
      const text = readFileSync(new URL(`../skills/${file}`, import.meta.url), 'utf8').replace(/^\s*> ?/gm, '')
      const blocks = [...text.matchAll(/^\s*```json\n([\s\S]*?)^\s*```$/gm)].flatMap(([, block = '']) =>
        /^\{.*\}\n\{/.test(block) ? block.trim().split('\n') : [block],
      )
      const inline = [...text.matchAll(/`(\{"(?:action|run)":[^`]*\})`/g)].map(([, call = '']) => call.replace('[...]', '[]'))
      return [...blocks, ...inline].map(one => ({ file, input: JSON.parse(one) }))
    },
  )
}

// A name that is wrong in the text costs every review a refused call.
test('what the skills say to send is what the tools take', () => {
  let count = 0
  for (const { file, input } of examples()) {
    // The rest is for the workflow, or a piece of a call.
    if (!('run' in input) && !('action' in input)) continue
    const name = 'action' in input ? (['measure', 'divide'].includes(input.action as string) ? 'review_target' : 'review_run') : 'finding' in input || 'check' in input || 'read' in input || 'not_checked' in input || 'rechecked' in input || 'conclusion' in input ? 'review_note' : 'review_delete'
    const schema = TOOLS.find(one => one.name === name)?.inputSchema as Schema
    // An example may name the choices there are, as "branch | uncommitted".
    const wrong = strays(schema, input, name).filter(stray => !/ is .*(?: \| |<)/.test(stray) && !/is missing$/.test(stray))
    assert.deepEqual(wrong, [], file)
    count += 1
  }
  assert.ok(count >= 10, `only ${count} examples were found`)
})

test('the plugin and the terminal view write the same command', () => {
  const cases = JSON.parse(readFileSync(new URL('../../../../contract/adversarial-review/commands.json', import.meta.url), 'utf8')) as {
    what: Asked['what']
    deep: boolean
    root: string
    cwd: string
    arguments: string | null
  }[]
  assert.ok(cases.length > 9)
  for (const { what, deep, root, cwd, arguments: expected } of cases) {
    const given = argsFor({ root, what, deep }, cwd)
    if (expected === null) assert.ok('refusal' in given, JSON.stringify(what))
    else assert.deepEqual(given, { args: expected })
  }
})
