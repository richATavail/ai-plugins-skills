/** What `/foreman-terminal` says once the person has a copy of the program: how to start its view. */

/** Where the copy goes, in foreman's folder. */
export const COPY_FOLDER = 'bin'

/**
 * How to start the view of a copy at `version`. The home folder is written as
 * the shell's own word for it, which fits a path with a space in it. The answer
 * is drawn as markdown, so what is to be typed is set in by four spaces.
 */
export function terminalWords(onWindows: boolean, version: string): string {
  const copy = onWindows ? `"$env:USERPROFILE\\.claude\\foreman\\${COPY_FOLDER}\\foreman.exe"` : `~/.claude/foreman/${COPY_FOLDER}/foreman`

  return [
    `Foreman's terminal view is ready (${version}). In ${onWindows ? 'PowerShell' : 'any terminal'}, in a project:`,
    '',
    `    ${onWindows ? '& ' : ''}${copy} view`,
    '',
    `For a short name, run this too, or add it to your ${onWindows ? 'PowerShell profile' : 'shell’s profile, such as ~/.zshrc'}:`,
    '',
    onWindows ? `    Set-Alias foreman ${copy}` : `    alias foreman='${copy}'`,
    '',
    'Then "foreman view" starts it. Your agents run builds and checks with the same program. The plugin keeps this copy up to date.',
  ].join('\n')
}
