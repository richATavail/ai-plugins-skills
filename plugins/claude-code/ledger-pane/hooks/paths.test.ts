import { describe, expect, test } from 'claude-code/testing'

import { isWholePath, windowsPath } from './paths.ts'

describe('paths', () => {
  // git prints an option it does not know as if it were its answer.
  test('a whole path is told from anything else', () => {
    for (const path of ['/work', '/', 'C:/work', 'C:\\work', 'c:/', '//server/share', '\\\\server\\share']) {
      expect(isWholePath(path)).toBe(true)
    }
    for (const path of ['', 'work', './work', 'C:', 'C:work', '--show-toplevel', '~/work', 'CC:/work']) {
      expect(isWholePath(path)).toBe(false)
    }
  })

  test('one folder has one spelling', () => {
    expect(windowsPath('c:\\work\\app\\')).toBe('C:/work/app')
  })
})
