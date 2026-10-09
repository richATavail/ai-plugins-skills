export const meta = {
  name: 'adversarial-review-deep',
  description: 'One reviewer per dimension in parallel, then an independent verifier tries to refute each finding',
  phases: [
    { title: 'Review', detail: 'one reviewer per dimension' },
    { title: 'Verify', detail: 'verifiers try to refute each finding' },
  ],
}

// Run by /adversarial-review when `deep` is given. Inputs, all required:
//   runDir          absolute run directory (findings.jsonl, checks.jsonl live here)
//   repoRoot        absolute repository root; agents may not be running in it
//   brief           the filled reviewer brief, as for a base review
//   dimensions      [{ name, focus }] one reviewer each
//   reviewerModel   Agent model value for reviewers
//   verifierModel   Agent model value for verifiers
//   verifierBatch   findings per verifier; 1 means one verifier per finding
// Returns { verdicts, unverified, failedDimensions, reviewers, verifiers }.
// The workflow cannot touch files; the coordinator writes `verdicts` to a
// file and applies them with runs.py, so no two agents rewrite findings.jsonl.

const REQUIRED = ['runDir', 'repoRoot', 'brief', 'dimensions', 'reviewerModel', 'verifierModel', 'verifierBatch']
for (const key of REQUIRED) {
  if (args === undefined || args === null || args[key] === undefined) {
    throw new Error(`adversarial-review-deep: missing arg ${key}`)
  }
}
const { runDir, repoRoot, brief, dimensions, reviewerModel, verifierModel, verifierBatch } = args

const FINDING = {
  type: 'object',
  properties: {
    id: { type: 'string' },
    severity: { enum: ['high', 'medium', 'low'] },
    dimension: { type: 'string' },
    file: { type: 'string' },
    line: { type: 'integer' },
    summary: { type: 'string' },
    failure_scenario: { type: 'string' },
    evidence: { type: 'string' },
    also_at: { type: 'array', items: { type: 'string' } },
    verdict: { enum: ['confirmed', 'plausible'] },
  },
  required: ['id', 'severity', 'dimension', 'summary', 'failure_scenario', 'verdict'],
}
const REVIEW_SCHEMA = {
  type: 'object',
  properties: { findings: { type: 'array', items: FINDING } },
  required: ['findings'],
}
const VERDICT_SCHEMA = {
  type: 'object',
  properties: {
    verdicts: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          id: { type: 'string' },
          refuted: { type: 'boolean' },
          verdict: { enum: ['confirmed', 'plausible'] },
          reason: { type: 'string' },
          located: { type: 'boolean' },
        },
        required: ['id', 'refuted', 'verdict', 'reason', 'located'],
      },
    },
  },
  required: ['verdicts'],
}

function reviewerPrompt(dim, index) {
  const prefix = `D${index + 1}`
  return [
    `You are one of ${dimensions.length} parallel reviewers. Your assignment is ONLY the`,
    `dimension "${dim.name}": ${dim.focus}`,
    `Ignore the instruction below to work through every dimension; the others are covered.`,
    `Number your findings ${prefix}-F1, ${prefix}-F2, ... so they cannot collide with the`,
    `other reviewers' ids in the shared file. Append one check line for your dimension to`,
    `${runDir}/checks.jsonl. When you finish, also reply with the findings you recorded as`,
    `structured output (the same objects, status omitted), since the verifiers receive them from you.`,
    ``,
    brief,
  ].join('\n')
}

function verifierPrompt(batch) {
  return [
    `You are an independent verifier. A reviewer reported the findings below about the`,
    `git repository at ${repoRoot} (your working directory may be elsewhere; run git with`,
    `-C and open files by absolute path). Try to REFUTE each one. You have not seen the`,
    `reviewer's reasoning and must not trust it: read the cited code and its callers and`,
    `trace the failure scenario through it, or run it, before deciding.`,
    ``,
    `For each finding, return refuted=true if the scenario does not follow from the code,`,
    `the code is documented as intentional, or you cannot reproduce or trace it. Default to`,
    `refuted=true when uncertain, and say what you could not establish. Return refuted=false`,
    `only when you traced it; then verdict is "confirmed" if you traced it end to end, else`,
    `"plausible". Do not modify any file in the repository. Give a one-sentence reason.`,
    `Set located=true only if you found and opened the file the finding cites inside`,
    `${repoRoot}. If you could not locate it there, set located=false: that means you`,
    `could not check, which is different from the finding being wrong.`,
    ``,
    `Findings:`,
    JSON.stringify(batch, null, 2),
  ].join('\n')
}

function chunk(items, size) {
  const out = []
  for (let i = 0; i < items.length; i += size) out.push(items.slice(i, i + size))
  return out
}

const results = await pipeline(
  dimensions,
  (dim, _item, index) =>
    agent(reviewerPrompt(dim, index), {
      label: `review:${dim.name}`,
      phase: 'Review',
      model: reviewerModel,
      agentType: 'general-purpose',
      schema: REVIEW_SCHEMA,
    }),
  async (review, dim) => {
    if (!review) return { dimension: dim.name, failed: true, verdicts: [], unverified: [] }
    const batches = chunk(review.findings, Math.max(1, verifierBatch))
    const outs = await parallel(
      batches.map((batch, b) => () =>
        agent(verifierPrompt(batch), {
          label: `verify:${dim.name}:${b + 1}`,
          phase: 'Verify',
          model: verifierModel,
          agentType: 'general-purpose',
          schema: VERDICT_SCHEMA,
        }),
      ),
    )
    const verdicts = []
    const unverified = []
    outs.forEach((out, b) => {
      if (!out) {
        unverified.push(...batches[b].map(f => f.id))
        return
      }
      // A verifier that never opened the cited file has not checked anything;
      // counting its "refuted" would discard a finding nobody examined.
      for (const v of out.verdicts) {
        if (v.located) verdicts.push(v)
        else unverified.push(v.id)
      }
    })
    // A finding the verifier silently skipped is unverified, not confirmed.
    const answered = new Set(verdicts.map(v => v.id))
    for (const f of review.findings) {
      if (!answered.has(f.id) && !unverified.includes(f.id)) unverified.push(f.id)
    }
    return { dimension: dim.name, failed: false, findingCount: review.findings.length, verdicts, unverified, batches: batches.length }
  },
)

const settled = results.map((r, i) => r || { dimension: dimensions[i].name, failed: true, verdicts: [], unverified: [] })
const failedDimensions = settled.filter(r => r.failed).map(r => r.dimension)
if (failedDimensions.length) log(`reviewers that did not return: ${failedDimensions.join(', ')}`)
const unverified = settled.flatMap(r => r.unverified)
if (unverified.length) log(`unverified findings: ${unverified.join(', ')}`)

return {
  verdicts: settled.flatMap(r => r.verdicts),
  unverified,
  failedDimensions,
  reviewers: dimensions.length,
  verifiers: settled.reduce((n, r) => n + (r.batches || 0), 0),
}
