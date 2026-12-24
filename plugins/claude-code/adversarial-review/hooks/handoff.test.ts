import { expect, test } from 'claude-code/testing'

import { appOf, argsFor, isAdapterChat, isForChat, nameOf } from './handoff.ts'
import type { Asked } from './handoff.ts'

const code = (marks: Record<string, 'picked' | 'excluded'>, deep = false): Asked => ({ root: '/r', what: { scope: 'code', marks }, deep })

// The view shows the person this command, so both must write it alike. The view's
// own tests and `integration/` run the shared cases in `contract/`.
test('what was picked becomes the command the pane would send', () => {
  expect(argsFor(code({ src: 'picked', 'src/gen': 'excluded' }, true), '/r')).toEqual({ args: '--path src --exclude src/gen deep' })
  expect(argsFor({ root: '/r', what: { scope: 'branch', base: 'main' }, deep: true }, '/r')).toEqual({ args: '--branch main deep' })
  expect(argsFor({ root: '/r', what: { scope: 'uncommitted' }, deep: false }, '/r')).toEqual({ args: '--uncommitted' })
})

// Git allows a backtick in a branch's name, and a skill would run what is in two.
test('a name that could run something is refused', () => {
  expect('refusal' in argsFor({ root: '/r', what: { scope: 'branch', base: 'a`id`' }, deep: false }, '/r')).toBe(true)
  expect('refusal' in argsFor(code({ 'a`id`': 'picked' }), '/r')).toBe(true)
})

test('only what is for this chat has the program run', () => {
  expect(isForChat([], 'one')).toBe(false)
  expect(isForChat(['chat-two.json', 'give-two-x.json'], 'one')).toBe(false)
  for (const name of ['call-x.json', 'give-one-x.json', 'chat-one.json']) expect(isForChat([name], 'one')).toBe(true)
})

test('a chat is known by its program and how it began', () => {
  const zed = { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts', CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1' }
  expect(isAdapterChat(zed)).toBe(true)
  // A script that the chat's own shell runs, which inherits the rest.
  expect(isAdapterChat({ ...zed, CLAUDE_CODE_CHILD_SESSION: '1' })).toBe(false)
  expect([
    appOf({ CLAUDE_CODE_ENTRYPOINT: 'cli', ZED_ENVIRONMENT: 'x' }),
    appOf({ ...zed, ZED_ENVIRONMENT: 'worktree-shell' }),
    appOf({ ...zed, __CFBundleIdentifier: 'dev.zed.Zed-Preview' }),
    appOf(zed),
  ]).toEqual(['Claude Code', 'Zed', 'Zed', 'Editor'])
  const turn = (text: string, role = 'user') => ({ role, text })
  expect(nameOf([turn('<command-name>/x</command-name>'), turn('Hello', 'assistant'), turn(' Fix\nthe  rounding ')])).toBe('Fix the rounding')
  expect(nameOf([turn('x'.repeat(80))])).toBe(`${'x'.repeat(59)}…`)
  expect(nameOf([])).toBe('')
})
