// Every one of these has to fail: a comparison that lets too much through would
// have the plugins' tests pass whatever the plugins do.
import { assert, execFile, execFileSync, readFileSync, test } from 'testing'

const wrong: Record<string, () => unknown> = {
  'equal: a number and a text': () => assert.equal(1, '1'),
  'equal: two alike objects': () => assert.equal({}, {}),
  'equal: zero and minus zero': () => assert.equal(0, -0),
  'notEqual: the same': () => assert.notEqual(1, 1),
  'ok: an empty text': () => assert.ok(''),
  'deepEqual: another value': () => assert.deepEqual({ a: [1, { b: 2 }] }, { a: [1, { b: 3 }] }),
  'deepEqual: one more': () => assert.deepEqual({ a: 1, b: 2 }, { a: 1 }),
  'deepEqual: one less': () => assert.deepEqual({ a: 1 }, { a: 1, b: 2 }),
  'deepEqual: undefined and not there': () => assert.deepEqual({ a: undefined }, {}),
  'deepEqual: undefined under another name': () => assert.deepEqual({ a: undefined }, { b: undefined }),
  'deepEqual: null and undefined': () => assert.deepEqual([null], [undefined]),
  'deepEqual: another order': () => assert.deepEqual([1, 2], [2, 1]),
  'deepEqual: a longer list': () => assert.deepEqual([1], [1, 2]),
  'deepEqual: a list and an object': () => assert.deepEqual([], {}),
  'deepEqual: of two sets': () => assert.deepEqual(new Set([1]), new Set([2])),
  'deepEqual: of two maps': () => assert.deepEqual(new Map([['a', 1]]), new Map([['a', 2]])),
  'deepEqual: of two days': () => assert.deepEqual(new Date(1), new Date(2)),
  'match: another text': () => assert.match('abc', /x/),
  'match: no text': () => assert.match(undefined as never, /undefined/),
  'doesNotMatch: a text that does': () => assert.doesNotMatch('abc', /b/),
  'rejects: what does not fail': () => assert.rejects(Promise.resolve(1)),
  'rejects: for another reason': () => assert.rejects(Promise.reject(new Error('one')), /other/),
  'rejects: with other fields': () => assert.rejects(Promise.reject(new Error('one')), { message: 'other' }),
  'a promise that fails': () => Promise.reject(new Error('late')),
  'a program that fails': () => execFileSync('git', ['no-such-word']),
  'a program that is not there': () =>
    new Promise<void>((resolve, reject) => execFile('no-such-program', [], (error: { code: string }) => (error?.code === 'ENOENT' ? reject(error) : resolve())).stdin.end('')),
  'a file that is not there': () => readFileSync('/no/such/file'),
}
for (const [name, work] of Object.entries(wrong)) test(name, work)
test('a skipped one', { skip: 'for a reason' }, () => undefined)
test('and one that passes', () => assert.deepEqual({ b: [1, new Set(['x'])], a: null }, { a: null, b: [1, new Set(['x'])] }))
