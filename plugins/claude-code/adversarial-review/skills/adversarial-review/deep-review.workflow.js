export const meta = {
  name: 'adversarial-review-deep',
  description: 'One reviewer per dimension in parallel, then an independent verifier tries to refute each finding',
  phases: [
    { title: 'Review', detail: 'one reviewer per dimension' },
    { title: 'Verify', detail: 'verifiers try to refute each finding' },
  ],
}

// Run by /adversarial-review when `deep` is given. Inputs, required unless
// marked optional:
//   runDir          absolute run directory (findings.jsonl, checks.jsonl live here)
//   repoRoot        absolute repository root; agents may not be running in it
//   brief           for a review of a change: where the reviewer's brief is, as
//                   the prompt of a base review says it
//   parts           ['P1', ...] the parts of a review of existing code, in
//                   place of `brief`: its brief is runDir/brief.md, and each
//                   part's files are listed in runDir/parts/<part>.txt
//   isGit           optional; false when repoRoot is not a git repository
//   change          optional; for a copy of an exact state, how to see the
//                   change and what was there before it
//   building        optional; what holds for building, as each verifier is told
//   dimensions      [{ name, focus }] one reviewer each, for every part
//   reviewerModel   Agent model value for reviewers, and how hard they think
//   reviewerEffort
//   verifierModel   the same for verifiers
//   verifierEffort
//   verifierBatch   findings per verifier; 1 means one verifier per finding
// Returns { verdicts, unverified, failedDimensions, failedReviewers, reviewers,
// verifiers }. `failedReviewers` holds ids such as D2, or P1-D2 with parts.
// The workflow cannot touch files. Reviewers record with the plugin's tool
// review_note, and the coordinator applies `verdicts` in one call of
// review_run, so no two agents rewrite findings.jsonl.

const parts = args?.parts ?? []
const REQUIRED = ['runDir', 'repoRoot', ...(parts.length ? [] : ['brief']), 'dimensions', 'reviewerModel', 'reviewerEffort', 'verifierModel', 'verifierEffort', 'verifierBatch']
for (const key of REQUIRED) {
  if (args === undefined || args === null || args[key] === undefined) {
    throw new Error(`adversarial-review-deep: missing arg ${key}`)
  }
}
const { runDir, repoRoot, brief, dimensions, reviewerModel, reviewerEffort, verifierModel, verifierEffort, verifierBatch, isGit = true, change, building } = args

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

if (!dimensions.length) throw new Error('adversarial-review-deep: no dimensions to review')

// One entry per reviewer. `id` names it in coverage.jsonl and in the result;
// `prefix` numbers its findings, and carries the part only when several parts
// write to the one findings file.
const assignments = dimensions.flatMap((dim, d) => {
  const plain = `D${d + 1}`
  if (!parts.length) return [{ dim, id: plain, prefix: plain, part: null }]
  return parts.map(part => ({
    dim,
    id: `${part}-${plain}`,
    prefix: parts.length > 1 ? `${part}-${plain}` : plain,
    part,
  }))
})
if (parts.length) assignments.sort((a, b) => parts.indexOf(a.part) - parts.indexOf(b.part))

function pathReviewerPrompt({ dim, id, prefix, part }) {
  return [
    `Read ${runDir}/brief.md and follow it, with these changes.`,
    `You are one of ${assignments.length} parallel reviewers. Your assignment is ONLY the`,
    `dimension "${dim.name}": ${dim.focus}`,
    `Ignore the brief's instruction to work through every dimension; the others are covered.`,
    `Your files are listed in ${runDir}/parts/${part}.txt, one per line, relative to ${repoRoot}.`,
    `Your reviewer name, for the files you record as read and your conclusion, is "${id}".`,
    `Number your findings ${prefix}-F1, ${prefix}-F2, ... so they cannot collide with the`,
    `other reviewers' ids in the one run. Record one check for your dimension. Give your`,
    `conclusion for your dimension alone, with "reviewer" set to your name. When`,
    `you finish, also reply with the findings you recorded as`,
    `structured output (the same objects, status omitted), since the verifiers receive them from you.`,
  ].join('\n')
}

function changeReviewerPrompt({ dim, id, prefix }) {
  return [
    `You are one of ${assignments.length} parallel reviewers. Your assignment is ONLY the`,
    `dimension "${dim.name}": ${dim.focus}`,
    `Ignore the brief's instruction to work through every dimension; the others are covered.`,
    `Your reviewer name is "${id}".`,
    `Number your findings ${prefix}-F1, ${prefix}-F2, ... so they cannot collide with the`,
    `other reviewers' ids in the one run. Record one check for your dimension. Give your`,
    `conclusion for your dimension alone, with "reviewer" set to your name. When`,
    `you finish, also reply with the findings you recorded as`,
    `structured output (the same objects, status omitted), since the verifiers receive them from you.`,
    ``,
    brief,
  ].join('\n')
}

function verifierPrompt(batch) {
  const where = isGit
    ? [
        `git repository at ${repoRoot} (your working directory may be elsewhere; run git with`,
        `-C and open files by absolute path). Try to REFUTE each one. You have not seen the`,
      ]
    : [
        `code at ${repoRoot} (your working directory may be elsewhere; open files by`,
        `absolute path). Try to REFUTE each one. You have not seen the`,
      ]
  return [
    // The plugin counts what this agent uses with the review by this line.
    `The findings are of the review in \`${runDir}\`.`,
    `You are an independent verifier. A reviewer reported the findings below about the`,
    ...where,
    `reviewer's reasoning and must not trust it: read the cited code and its callers and`,
    `trace the failure scenario through it, or run it, before deciding.`,
    ...(change === undefined ? [] : [`That code is a copy of the state that was reviewed. ${change}`]),
    ...(building === undefined ? [] : [building]),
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

function label({ dim, part }) {
  return parts.length > 1 ? `${part}:${dim.name}` : dim.name
}

const results = await pipeline(
  assignments,
  assignment =>
    agent(assignment.part ? pathReviewerPrompt(assignment) : changeReviewerPrompt(assignment), {
      label: `review:${label(assignment)}`,
      phase: 'Review',
      model: reviewerModel,
      effort: reviewerEffort,
      agentType: 'general-purpose',
      schema: REVIEW_SCHEMA,
    }),
  async (review, assignment) => {
    const { dim, id } = assignment
    if (!review) return { id, dimension: dim.name, failed: true, verdicts: [], unverified: [] }
    const batches = chunk(review.findings, Math.max(1, verifierBatch))
    const outs = await parallel(
      batches.map((batch, b) => () =>
        agent(verifierPrompt(batch), {
          label: `verify:${label(assignment)}:${b + 1}`,
          phase: 'Verify',
          model: verifierModel,
          effort: verifierEffort,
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
        const { located, ...verdict } = v
        if (located) verdicts.push(verdict)
        else unverified.push(v.id)
      }
    })
    // A finding the verifier silently skipped is unverified, not confirmed.
    const answered = new Set(verdicts.map(v => v.id))
    for (const f of review.findings) {
      if (!answered.has(f.id) && !unverified.includes(f.id)) unverified.push(f.id)
    }
    return { id, dimension: dim.name, failed: false, findingCount: review.findings.length, verdicts, unverified, batches: batches.length }
  },
)

const settled = results.map((r, i) => r || { id: assignments[i].id, dimension: assignments[i].dim.name, failed: true, verdicts: [], unverified: [] })
const failed = settled.filter(r => r.failed)
const failedDimensions = [...new Set(failed.map(r => r.dimension))]
const failedReviewers = failed.map(r => r.id)
if (failed.length) log(`reviewers that did not return: ${failed.map(r => `${r.id} (${r.dimension})`).join(', ')}`)
const unverified = settled.flatMap(r => r.unverified)
if (unverified.length) log(`unverified findings: ${unverified.join(', ')}`)

return {
  verdicts: settled.flatMap(r => r.verdicts),
  unverified,
  failedDimensions,
  failedReviewers,
  reviewers: assignments.length,
  verifiers: settled.reduce((n, r) => n + (r.batches || 0), 0),
}
