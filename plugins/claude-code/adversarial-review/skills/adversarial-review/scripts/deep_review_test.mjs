// Tests deep-review.workflow.js without starting any agent: the workflow's
// host functions are replaced by ones that record the prompts it sends.
//
// Usage: node deep_review_test.mjs [WORKFLOW_FILE]

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const file = process.argv[2] ?? new URL('../deep-review.workflow.js', import.meta.url)
const source = readFileSync(file, 'utf8').replace(/^export const meta/, 'const meta')
const AsyncFunction = (async () => {}).constructor
const workflow = new AsyncFunction('args', 'agent', 'pipeline', 'parallel', 'log', source)

const DIMENSIONS = [
  { name: 'test-gaps', focus: 'behavior no test pins' },
  { name: 'public-interface', focus: 'broken contracts' },
]
const CHANGE = {
  runDir: '/r/run', repoRoot: '/r', brief: 'THE BRIEF', dimensions: DIMENSIONS,
  reviewerModel: 'big', reviewerEffort: 'high', verifierModel: 'small', verifierEffort: 'medium', verifierBatch: 1,
}
const { brief: _, ...PATH } = { ...CHANGE, isGit: true }

// Runs the workflow. Each reviewer reports one finding, numbered by the
// prefix its prompt gives it, unless `fails` names that prefix.
async function run(args, fails = [], unanswered = []) {
  const calls = []
  const agent = async (prompt, options) => {
    calls.push({ prompt, ...options })
    if (options.phase === 'Verify') {
      const id = /"id": "([^"]+)"/.exec(prompt)[1]
      if (unanswered.includes(id)) return null
      return { verdicts: [{ id, refuted: false, verdict: 'confirmed', reason: 'r', located: true }] }
    }
    const prefix = /Number your findings (\S+)-F1/.exec(prompt)[1]
    return fails.includes(prefix) ? null : { findings: [{ id: `${prefix}-F1` }] }
  }
  const parallel = thunks => Promise.all(thunks.map(thunk => thunk()))
  const pipeline = (items, ...stages) =>
    Promise.all(items.map(async (item, i) => {
      let value = item
      for (const stage of stages) value = await stage(value, item, i)
      return value
    }))
  const result = await workflow(args, agent, pipeline, parallel, () => {})
  return { result, reviews: calls.filter(c => c.phase === 'Review'), checks: calls.filter(c => c.phase === 'Verify') }
}

const tests = {
  // A review of a change must not notice that parts exist.
  'a change gets one reviewer per dimension and the whole brief': async () => {
    const { result, reviews, checks } = await run(CHANGE)
    assert.deepEqual(reviews.map(r => r.label), ['review:test-gaps', 'review:public-interface'])
    assert.ok(reviews[1].prompt.startsWith('You are one of 2 parallel reviewers.'))
    assert.ok(reviews[1].prompt.includes('D2-F1, D2-F2'))
    assert.ok(reviews[1].prompt.endsWith('\n\nTHE BRIEF'))
    assert.ok(!reviews[1].prompt.includes('coverage'))
    // It names itself in its conclusion, which is of its own dimension alone.
    assert.ok(reviews[1].prompt.includes('is "D2"'))
    assert.ok(reviews[1].prompt.includes('conclusion'))
    assert.ok(checks[0].prompt.includes('git repository at /r'))
    // By this the plugin knows whose cost a verifier is.
    assert.ok(checks.every(c => c.prompt.includes('The findings are of the review in `/r/run`.\n')))
    // As review_run takes them: whether a verifier found the file is told apart.
    assert.deepEqual(result.verdicts[0], { id: 'D1-F1', refuted: false, verdict: 'confirmed', reason: 'r' })
    assert.deepEqual(result.verdicts.map(v => v.id), ['D1-F1', 'D2-F1'])
  },
  // Every part needs every dimension, and ids that cannot collide in the
  // one findings file.
  'parts are crossed with dimensions': async () => {
    const { result, reviews, checks } = await run({ ...PATH, parts: ['P1', 'P2'] })
    assert.deepEqual(result.verdicts.map(v => v.id), ['P1-D1-F1', 'P1-D2-F1', 'P2-D1-F1', 'P2-D2-F1'])
    assert.equal(result.reviewers, 4)
    const last = reviews[3].prompt
    assert.ok(last.includes('/r/run/brief.md'))
    assert.ok(last.includes('/r/run/parts/P2.txt'))
    assert.ok(last.includes('is "P2-D2"'))
    assert.ok(last.includes('broken contracts'))
    assert.ok(reviews.every(r => r.model === 'big' && r.effort === 'high'))
    assert.ok(checks.every(c => c.model === 'small' && c.effort === 'medium'))
  },
  // An undivided target keeps the ids people know; coverage still names it.
  'one part keeps plain finding ids': async () => {
    const { result, reviews } = await run({ ...PATH, parts: ['P1'] })
    assert.deepEqual(result.verdicts.map(v => v.id), ['D1-F1', 'D2-F1'])
    assert.ok(reviews[0].prompt.includes('is "P1-D1"'))
  },
  // A lost reviewer is named exactly: its dimension may have been covered
  // in the other part.
  'a reviewer that does not return is named': async () => {
    const { result } = await run({ ...PATH, parts: ['P1', 'P2'] }, ['P2-D1'])
    assert.deepEqual(result.failedReviewers, ['P2-D1'])
    assert.deepEqual(result.failedDimensions, ['test-gaps'])
    assert.equal(result.verdicts.length, 3)
  },
  // The report says so: it is given to review_run as it is.
  'a finding that no verifier answers is named': async () => {
    const { result } = await run(CHANGE, [], ['D1-F1'])
    assert.deepEqual([result.unverified, result.verdicts.map(v => v.id)], [['D1-F1'], ['D2-F1']])
    const failed = await run(CHANGE, ['D2'])
    assert.deepEqual(failed.result.failedReviewers, ['D2'])
  },
  // Told of a repository that is not there, an agent wastes its time on git.
  'no one is told of git where there is none': async () => {
    const { reviews, checks } = await run({ ...PATH, isGit: false, parts: ['P1'] })
    for (const call of [...reviews, ...checks]) assert.ok(!/\bgit\b/.test(call.prompt), call.prompt)
    assert.ok(checks[0].prompt.includes('/r'))
  },
  // A copy has only the later state, and what cannot be traced is refuted.
  'a verifier, who reads no brief, is told what holds for building': async () => {
    const { checks } = await run({ ...CHANGE, building: 'RUN NO BUILD' })
    assert.ok(checks.length > 0)
    for (const check of checks) assert.ok((check.prompt ?? check).includes('RUN NO BUILD'))
    const { checks: others } = await run(CHANGE)
    for (const check of others) assert.ok(!(check.prompt ?? check).includes('undefined'))
  },
  'a verifier is told how to see what a change took away': async () => {
    const { checks } = await run({ ...CHANGE, isGit: false, change: 'SEE THE PATCH' })
    assert.ok(checks.length > 0 && checks.every(c => c.prompt.includes('SEE THE PATCH')))
    const plain = await run(CHANGE)
    assert.ok(plain.checks.every(c => !c.prompt.includes('undefined') && !c.prompt.includes('is a copy')))
  },
  // No dimensions would start no one and look like a clean review.
  'dimensions are required': async () => {
    await assert.rejects(run({ ...PATH, parts: ['P1'], dimensions: [] }), /no dimensions/)
  },
  // Without either there is nothing to review.
  'a brief or parts are required': async () => {
    await assert.rejects(run(PATH), /missing arg brief/)
    await assert.rejects(run({ ...PATH, parts: [] }), /missing arg brief/)
    const { reviewerEffort: _, ...without } = CHANGE
    await assert.rejects(run(without), /missing arg reviewerEffort/)
  },
}

for (const [name, test] of Object.entries(tests)) {
  try {
    await test()
  } catch (error) {
    process.stderr.write(`FAILED: ${name}\n${error.message}\n`)
    process.exitCode = 1
  }
}
if (!process.exitCode) process.stdout.write('self-test passed\n')
