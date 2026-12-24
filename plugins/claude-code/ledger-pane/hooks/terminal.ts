/**
 * What `/ledger-terminal` says once the person has a copy of the program:
 * how to start its view, by the path that stays, and by a short name. What
 * they add to their shell is theirs to add.
 */

/** Where the copy goes, in the ledger's folder. */
export const COPY_FOLDER = 'bin'

/**
 * How to start the view of a copy at `version`. The home folder is written as
 * the shell's own word for it, which fits a path with a space in it and can be
 * shown to others. Not `lp` for short: PowerShell keeps that for printing. The
 * answer is drawn as markdown, so what is to be typed is set in by four spaces,
 * as code: a backslash before a dot would be lost.
 */
export function terminalWords(onWindows: boolean, version: string): string {
  const copy = onWindows
    ? `"$env:USERPROFILE\\.claude\\ledger-pane\\${COPY_FOLDER}\\ledger-pane.exe"`
    : `~/.claude/ledger-pane/${COPY_FOLDER}/ledger-pane`

  return [
    `The ledger’s terminal view is ready (${version}). In ${onWindows ? 'PowerShell' : 'any terminal'}:`,
    '',
    `    ${onWindows ? '& ' : ''}${copy} view`,
    '',
    `For a short name, run this too, or add it to your ${onWindows ? 'PowerShell profile to have it in every new window' : 'shell’s profile, such as ~/.zshrc, to have it in every new terminal'}:`,
    '',
    onWindows ? `    Set-Alias ledger ${copy}` : `    alias ledger='${copy}'`,
    '',
    'Then "ledger view" starts it. The plugin keeps this copy up to date.',
  ].join('\n')
}
