export type Severity = 'high' | 'medium' | 'low'

export type Counts = { high: number; medium: number; low: number }

export type FindingView = {
  id: string
  severity: Severity
  status: string
  dimension: string
  file: string
  line: number
  summary: string
  failureScenario: string
  verdict: string
  evidence: string
  alsoAt: string[]
}

export type RunView = {
  runId: string
  state: string
  // Whether `runs.py close` has marked the run finished.
  closed: boolean
  review: string
  mode: string
  variant: string
  counts: Counts
  findings: FindingView[]
  checks: number
  root: string
}

export type RunChoice = {
  id: string
  when: string
  standing: string
  text: string
}

export type Excerpt = {
  id: string
  path: string
  // The cited line, with the lines before and after it; either side is ''
  // at the start or end of the file.
  line: number
  before: string
  cited: string
  after: string
  startLine: number
}

declare module 'claude-code' {
  interface PluginState {
    'adversarial-review-pane': {
      run: RunView | null
      selected: string | null
      filter: Severity | null
      picking: boolean
      pinned: string | null
      runs: string[]
      // The id of the closed run whose deletion awaits a y or x.
      deleting: string | null
      choices: RunChoice[]
      excerpt: Excerpt | null
    }
  }
}
