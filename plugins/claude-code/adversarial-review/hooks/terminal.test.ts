import { describe, expect, test } from 'claude-code/testing'

import { terminalWords } from './terminal.ts'

describe('what /review-terminal says', () => {
  test('on a Mac or Linux', async () => {
    expect(terminalWords(false, '0.9.0')).toBe(
      [
        'The terminal view of reviews is ready (0.9.0). In any terminal:',
        '',
        '    ~/.claude/adversarial-review/bin/adversarial-review view',
        '',
        'For a short name, run this too, or add it to your shell’s profile, such as ~/.zshrc, to have it in every new terminal:',
        '',
        "    alias reviews='~/.claude/adversarial-review/bin/adversarial-review'",
        '',
        'Then "reviews view" starts it, in a project. The plugin keeps this copy up to date.',
      ].join('\n'),
    )
  })

  // PowerShell runs a quoted path only after `&`.
  test('on Windows, for PowerShell', async () => {
    expect(terminalWords(true, '0.9.0')).toBe(
      [
        'The terminal view of reviews is ready (0.9.0). In PowerShell:',
        '',
        '    & "$env:USERPROFILE\\.claude\\adversarial-review\\bin\\adversarial-review.exe" view',
        '',
        'For a short name, run this too, or add it to your PowerShell profile to have it in every new window:',
        '',
        '    Set-Alias reviews "$env:USERPROFILE\\.claude\\adversarial-review\\bin\\adversarial-review.exe"',
        '',
        'Then "reviews view" starts it, in a project. The plugin keeps this copy up to date.',
      ].join('\n'),
    )
  })

  // An answer is drawn as markdown, which takes the backslash out of `\\.claude`
  // unless it is code: a line set in by four spaces, after an empty one.
  test('the lines to type are code', async () => {
    for (const onWindows of [false, true]) {
      const lines = terminalWords(onWindows, '0.9.0').split('\n')
      const typed = lines.flatMap((line, at) => (/[\\/]bin[\\/]/.test(line) ? [at] : []))
      expect(typed).toHaveLength(2)
      for (const at of typed) {
        expect(lines[at]).toMatch(/^ {4}\S/)
        expect(lines[at - 1]).toBe('')
      }
    }
  })
})
