/** What running one command printed, as a {@link CommandRunner} hands it back. */
export type CommandResult = {
  exitCode: number
  stdout: string
  stderr: string
  // Whether the runner kept only the start of a long output; left out by one
  // that keeps it all.
  isStdoutTruncated?: boolean
}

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
  // By whoever acted on it; '' where they gave none.
  ownSeverity: string
  resolution: string
  // The command that showed what became of it, and what it showed; '' for none.
  settledCommand: string
  settledShowed: string
  // Whether a verifier was to answer on it, and none did.
  isUnverified: boolean
  // Whether it was there before the change that was reviewed, which does not
  // wait for it.
  isOlder: boolean
}

/** Something that was not checked, with its ID, why, and what somebody did about it since. */
export type GapView = { what: string; why: string; followedUp?: string }

export type RunView = {
  runId: string
  state: string
  // Whether closing it has marked the run finished.
  closed: boolean
  review: string
  mode: string
  variant: string
  // 'change' for a diff, 'path' for existing code.
  target: string
  // Less the older ones, which are counted by themselves.
  counts: Counts
  older: number
  findings: FindingView[]
  // Recorded findings that could not be read, so are missing from the rest.
  unreadable: number
  checks: number
  // The model, its effort, the profile, and that a session started it; '' where
  // the run does not say.
  reviewer: string
  // How the worktree differs by now from the exact state reviewed; '' where it
  // does not, and for a review of the live files.
  movedOn: string
  // What the reviewers concluded together; '' while they are at work, and for
  // a run from before they were asked.
  conclusion: string
  // Why, by each of them.
  reasons: string[]
  gaps: GapView[]
  // Where the paths of its findings start: the worktree that was reviewed, or
  // the main checkout once that is gone.
  root: string
  // Where the code beside a finding is read: there, or, once the worktree is
  // gone, in the copy that was reviewed, while there is one.
  codeRoot: string
  // The run's own folder.
  folder: string
  // The worktree it is of, by what was checked out there, where the worktrees
  // of a repository share one place for their reviews, or did when it began;
  // else ''.
  worktree: string
  isWorktreeGone: boolean
  // What it cost and how long it took, in the program's words; '' where that
  // is not known.
  cost: string
  // How many other reviews are at work.
  othersRunning: number
}

/** What the person decided about a path in the new-review tree. */
export type Mark = 'picked' | 'excluded'

/** Marks by path from the root of the tree; '' is the root itself. */
export type Marks = Record<string, Mark>

/** A file or folder in the new-review tree. */
export type Entry = {
  // From the root of the tree; '' is the root itself.
  path: string
  isFolder: boolean
  // Shown beside the name, such as why the folder is likely left out; '' for none.
  note: string
  // Git ignores it, so a pick of a folder above does not bring it in.
  isIgnored: boolean
  // Likely build output, or a repository of its own: a pick of a folder above
  // does not settle whether it is reviewed.
  isAside: boolean
  // A link the review does not follow, so it cannot be marked.
  isFixed: boolean
}

/** The new-review screens: what kind of review, then the tree. */
export type Builder = {
  step: 'closed' | 'choose' | 'tree'
  marks: Marks
  open: string[]
  listing: Record<string, Entry[]>
  deep: boolean
  // The root of the tree and the session's directory, both without links.
  root: string
  cwd: string
  isGit: boolean
  // By folder, what went wrong or was cut when it was last read.
  trouble: Record<string, string>
  // What happened last, shown under the keys; '' for nothing.
  message: string
}

/** One line of the new-review tree. */
export type Row = {
  entry: Entry
  depth: number
  isOpen: boolean
  // The mark set on this path, and the one in force: its own, else the
  // nearest above, where the review follows that.
  own: Mark | null
  effective: Mark | null
}

export type RunChoice = {
  id: string
  when: string
  standing: string
  text: string
  // As for a run; '' where it need not be said.
  worktree: string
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
    'adversarial-review': {
      run: RunView | null
      selected: string | null
      filter: Severity | null
      picking: boolean
      // Whether the reasons for the conclusion, and the gaps, are open.
      explaining: boolean
      pinned: string | null
      runs: string[]
      // The id of the closed run whose deletion awaits a y or x.
      deleting: string | null
      choices: RunChoice[]
      excerpt: Excerpt | null
      builder: Builder
    }
  }
}
