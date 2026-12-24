import { describe, expect, test } from 'claude-code/testing'

import { terminalWords } from './terminal.ts'

describe('what /ledger-terminal says', () => {
  test('on a Mac or Linux', async () => {
    expect(terminalWords(false, '3.1.0')).toBe(
      [
        'The ledger’s terminal view is ready (3.1.0). In any terminal:',
        '',
        '    ~/.claude/ledger-pane/bin/ledger-pane view',
        '',
        'For a short name, run this too, or add it to your shell’s profile, such as ~/.zshrc, to have it in every new terminal:',
        '',
        "    alias ledger='~/.claude/ledger-pane/bin/ledger-pane'",
        '',
        'Then "ledger view" starts it. The plugin keeps this copy up to date.',
      ].join('\n'),
    )
  })

  // PowerShell runs a quoted path only after `&`, and `lp` is its printer.
  test('on Windows, for PowerShell', async () => {
    expect(terminalWords(true, '3.1.0')).toBe(
      [
        'The ledger’s terminal view is ready (3.1.0). In PowerShell:',
        '',
        '    & "$env:USERPROFILE\\.claude\\ledger-pane\\bin\\ledger-pane.exe" view',
        '',
        'For a short name, run this too, or add it to your PowerShell profile to have it in every new window:',
        '',
        '    Set-Alias ledger "$env:USERPROFILE\\.claude\\ledger-pane\\bin\\ledger-pane.exe"',
        '',
        'Then "ledger view" starts it. The plugin keeps this copy up to date.',
      ].join('\n'),
    )
  })

  // An answer is drawn as markdown, which takes the backslash out of `\\.claude`
  // unless it is code: a line set in by four spaces, after an empty one.
  test('the lines to type are code', async () => {
    for (const onWindows of [false, true]) {
      const lines = terminalWords(onWindows, '3.1.0').split('\n')
      const typed = lines.flatMap((line, at) => (/[\\/]bin[\\/]/.test(line) ? [at] : []))
      expect(typed).toHaveLength(2)
      for (const at of typed) {
        expect(lines[at]).toMatch(/^ {4}\S/)
        expect(lines[at - 1]).toBe('')
      }
    }
  })
})
