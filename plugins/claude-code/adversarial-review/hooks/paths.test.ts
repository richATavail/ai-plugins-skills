import { expect, test } from 'claude-code/testing'

import { folderAt, placeIn, resolveInside, rootOf, rootsAbove, wayFrom, windowsPath } from './paths.ts'

// Claude Code and git name one folder differently on Windows.
test('a Windows path has one spelling', () => {
  for (const [given, kept] of [
    ['c:\\work\\app\\', 'C:/work/app'],
    ['C:/work/app', 'C:/work/app'],
    ['\\\\?\\C:\\work', 'C:/work'],
    ['\\\\?\\UNC\\server\\share\\x', '//server/share/x'],
    ['c:', 'C:/'],
  ] as const) {
    expect(windowsPath(given)).toBe(kept)
  }
})

test('the runs are looked for in each folder above, on either system', () => {
  expect(rootsAbove('/work/app')).toEqual(['/work/app', '/work', ''])
  expect(rootsAbove('/')).toEqual([''])
  expect(rootsAbove('C:/work/app')).toEqual(['C:/work/app', 'C:/work', 'C:'])
  expect(rootsAbove('C:/')).toEqual(['C:'])
  // A server is no folder, and to look at one is to call it.
  expect(rootsAbove('//server/share/app')).toEqual(['//server/share/app', '//server/share'])
})

test('a root can be joined to and turned back into its folder', () => {
  for (const folder of ['/', '/work', 'C:/', 'C:/work', '//server/share']) expect(folderAt(rootOf(folder))).toBe(folder)
})

test('a folder is placed in a root by whole names, on Windows in any case', () => {
  expect(placeIn('/r', '/r/a/b')).toBe('a/b')
  expect(placeIn('/r', '/r')).toBe('')
  expect(placeIn('/r', '/rest')).toBe(null)
  expect(placeIn('/R', '/r/a')).toBe(null)
  expect(placeIn('', '/a')).toBe('a')
  expect(placeIn('C:/Work', 'C:/work/A')).toBe('A')
  expect(placeIn('C:/work', 'D:/work/a')).toBe(null)
  expect(placeIn('//server/share', '/server/share/a')).toBe(null)
})

test('the way between two folders is short', () => {
  expect(wayFrom('/r/src', '/r/lib/a')).toBe('../lib/a')
  expect(wayFrom('/r', '/r/')).toBe('.')
  expect(wayFrom('C:/Work/src', 'C:/work/lib')).toBe('../lib')
})

test('a finding path leads only to files inside the project', () => {
  // The path is model output: it must not read or open anything outside root.
  for (const [file, found] of [
    ['src/a.py', '/r/repo/src/a.py'],
    ['./src//a.py', '/r/repo/src/a.py'],
    ['/r/repo/src/a.py', '/r/repo/src/a.py'],
    ['src/../a.py', '/r/repo/a.py'],
    ['a\\b', '/r/repo/a\\b'],
    ['../etc/passwd', null],
    ['src/../../etc/passwd', null],
    ['/etc/passwd', null],
    ['/r/repo-other/x', null],
    ['/r/repo', null],
    ['', null],
    ['a\0', null],
  ] as const) {
    expect(resolveInside('/r/repo', file)).toBe(found)
  }
  expect(resolveInside('relative', 'a.py')).toBe(null)
  expect(resolveInside('', '/etc/hosts')).toBe(null)
})

test('on Windows too, however the path is written', () => {
  for (const [file, found] of [
    ['src\\a.py', 'C:/r/Repo/src/a.py'],
    ['c:\\R\\repo\\src\\a.py', 'C:/r/Repo/src/a.py'],
    ['C:/r/Repo/a.py', 'C:/r/Repo/a.py'],
    ['..\\secret', null],
    ['D:\\r\\Repo\\a.py', null],
    // Of the drive that is at hand, whichever that is.
    ['\\r\\Repo\\a.py', null],
    ['D:a.py', null],
    ['\\\\server\\share\\x', null],
    ['//server/share/x', null],
    ['a.py:hidden', null],
  ] as const) {
    expect(resolveInside('C:/r/Repo', file)).toBe(found)
  }
  expect(resolveInside('//server/share', 'a\\b')).toBe('//server/share/a/b')
  expect(resolveInside('//server/share', '\\\\server\\other\\b')).toBe(null)
})
