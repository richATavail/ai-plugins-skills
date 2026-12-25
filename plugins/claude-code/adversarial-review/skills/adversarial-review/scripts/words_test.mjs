// Holds the words Claude acts on to what runs on every system: the plugin's
// tools, and no step that needs Python or a Unix shell (DESIGN.md §9.1).
//
// Usage: node words_test.mjs

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const skills = new URL('../../', import.meta.url)
const FILES = [
  'adversarial-review/SKILL.md',
  'adversarial-review/path-review.md',
  'adversarial-review/reviewer-brief.md',
  'adversarial-review/deep-review.workflow.js',
  'adversarial-review-resolve/SKILL.md',
]
// Each with the step of 0.7.1 it would have caught.
const STRANGE = [
  [/scripts\/|\b(?:runs|target|render_report)\.py\b/, 'python3 -B ${CLAUDE_SKILL_DIR}/scripts/runs.py list'],
  [/\bjq\b/, "jq -s 'group_by(.severity)' findings.jsonl"],
  [/<<|>>/, "cat >> {{RUN_DIR}}/checks.jsonl <<'JSON'"],
  [/(?<!`)\$\(/, 'git diff $(git merge-base main HEAD)'],
  [/"\$[A-Z]|\$(?:RUN_DIR|ROOT)\b/, 'write it to `$RUN_DIR/brief.md`'],
  [/\b(?:mkdir|printf|rm|chmod|sed|awk|xargs) -?/, 'mkdir -p "$RUN_DIR"'],
  [/^```(?:bash|sh)$/m, '```bash'],
  [/--(?:note|resolution|by|root|cwd|keep|leave-out|part|scope|write)\b/, 'name that id in the suggested `--note`'],
]
const TOOLS = ['review_start', 'review_target', 'review_run', 'review_note', 'review_delete']

let failed = false
const check = (name, test) => {
  try {
    test()
  } catch (error) {
    process.stderr.write(`FAILED: ${name}\n${error.message}\n`)
    failed = true
  }
}

check('each pattern finds what it is for', () => {
  for (const [pattern, old] of STRANGE) assert.match(old, pattern)
})

const texts = Object.fromEntries(FILES.map(file => [file, readFileSync(new URL(file, skills), 'utf8')]))
for (const [file, text] of Object.entries(texts)) {
  check(`${file} asks for nothing that some system lacks`, () => {
    for (const [pattern] of STRANGE) {
      const line = text.split('\n').find(one => pattern.test(one))
      assert.equal(line, undefined, `${pattern}: ${line}`)
    }
  })
  check(`${file} names only tools that there are`, () => {
    // `review_run` and the like, by themselves or by the whole name.
    const named = text.match(/\breview_[a-z]+\b|(?<=mcp__adversarial-review__)\w+/g) ?? []
    for (const name of named) assert.ok(TOOLS.includes(name), name)
  })
  check(`${file} has examples that are JSON`, () => {
    for (const [, example] of text.matchAll(/^\s*(?:> )?```json\n([\s\S]*?)^\s*(?:> )?```$/gm)) {
      // The hand-off has one call to a line, quoted.
      const plain = example.replace(/^\s*> ?/gm, '')
      const calls = /^\{.*\}\n\{/.test(plain) ? plain.trim().split('\n') : [plain]
      for (const call of calls) JSON.parse(call)
    }
  })
}

check('whoever is to use a tool is told how to load it', () => {
  const brief = texts['adversarial-review/reviewer-brief.md']
  assert.ok(brief.includes('select:mcp__adversarial-review__review_note'))
  // Reviewers of every kind get the brief's text above its marker.
  assert.ok(brief.indexOf('select:mcp') < brief.indexOf('END OF BRIEF'))
  assert.ok(texts['adversarial-review/SKILL.md'].includes('mcp__adversarial-review__review_run'))
  assert.ok(texts['adversarial-review-resolve/SKILL.md'].includes('mcp__adversarial-review__review_run'))
})

if (failed) process.exitCode = 1
else process.stdout.write('self-test passed\n')
