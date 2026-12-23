/**
 * Where a session belongs, asked of the real `git` and the ledger's own
 * program, on real repositories and transcripts: the flags are git's to
 * accept, which a stand-in cannot tell. Run with
 * `node --test integration/whereabouts.integration.ts`.
 */
import assert from 'node:assert/strict'
import { mkdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs'
import { posix } from 'node:path'
import { test } from 'node:test'

import { windowsPath } from '../hooks/paths.ts'
import { earlierSessions, endedAs, repositoryAt } from '../hooks/whereabouts.ts'
import { command, freshFolder, program } from './harness.ts'

/** A new folder by the name git gives it, whatever leads there. */
const realFolder = (): string => {
  const folder = realpathSync.native(freshFolder())
  return process.platform === 'win32' ? windowsPath(folder) : folder
}

/** Runs git with an identity of its own, so the person's settings are not needed. */
const git = async (folder: string, ...args: string[]): Promise<void> => {
  const ran = await command(['git', '-C', folder, '-c', 'user.name=t', '-c', 'user.email=t@t.test', '-c', 'commit.gpgsign=false', ...args], folder)
  assert.equal(ran.exitCode, 0, ran.stderr)
}

/** A repository with one commit, as a linked tree needs. */
const repository = async (path: string): Promise<string> => {
  mkdirSync(path, { recursive: true })
  await git(path, 'init', '-q')
  await git(path, 'commit', '-q', '--allow-empty', '-m', 'first')
  return path
}

// The bug this is for: the root's own repository, whatever is nested in it.
test('a folder’s repository is the one it is in, not one inside or around that', async () => {
  const top = realFolder()
  const project = await repository(posix.join(top, 'project'))
  const nested = await repository(posix.join(project, 'nested'))
  mkdirSync(posix.join(project, 'a', 'b'), { recursive: true })
  assert.equal((await repositoryAt(command, project))?.root, project)
  assert.equal((await repositoryAt(command, posix.join(project, 'a', 'b')))?.root, project)
  assert.equal((await repositoryAt(command, nested))?.root, nested)
})

test('a linked working tree is its main one', async () => {
  const top = realFolder()
  const project = await repository(posix.join(top, 'project'))
  await git(project, 'worktree', 'add', '-q', posix.join(top, 'tree'))
  assert.equal((await repositoryAt(command, posix.join(top, 'tree')))?.root, project)
})

test('the origin’s address is given when there is one', async () => {
  const project = await repository(posix.join(realFolder(), 'project'))
  assert.equal((await repositoryAt(command, project))?.remote, null)
  await git(project, 'remote', 'add', 'origin', 'https://git.test/project')
  assert.equal((await repositoryAt(command, project))?.remote, 'https://git.test/project')
})

test('outside a repository, in no folder, or with no git, there is none', async () => {
  const folder = realFolder()
  assert.equal(await repositoryAt(command, folder), null)
  assert.equal(await repositoryAt(command, posix.join(folder, 'missing')), null)
  assert.equal(await repositoryAt(async () => Promise.reject(new Error('git: not found')), folder), null)
})

// git prints an option it does not know and calls that success.
test('an option printed back is not taken for a path', async () => {
  const old = async () => ({ exitCode: 0, stdout: '--show-toplevel\n--absolute-git-dir\n', stderr: '' })
  assert.equal(await repositoryAt(old, '/work'), null)
})

/** The line as Claude Code 2.1.354 wrote it, naming what a session drew on and what it was forked from. */
const derived = (id: string, ...forks: string[]): string =>
  `${JSON.stringify({ type: 'derived-from', v: 1, sessionId: id, sessions: [{ type: 'claude_code_session', id: 'drawn-on', via: 'compact' }, ...forks.map(fork => ({ type: 'claude_code_session', id: fork, via: 'fork' }))] })}\n`

/** Claude Code's folder holding these transcripts, by their path under `projects`. */
const claudeFolder = (transcripts: Record<string, string>): string => {
  const folder = freshFolder()
  for (const [path, text] of Object.entries(transcripts)) {
    mkdirSync(posix.join(folder, 'projects', path, '..'), { recursive: true })
    writeFileSync(posix.join(folder, 'projects', path), text)
  }
  return folder
}

test('the session forked from is found by the new one’s name, among others', async () => {
  const folder = claudeFolder({
    '-work-a/old.jsonl': `{"type":"mode"}\n${derived('old', 'older')}`,
    '-work-b/new.jsonl': `{"type":"mode"}\n${derived('new', 'old')}{"type":"user"}\n`,
    '-work-b/plain.jsonl': `{"type":"user","text":"\\"type\\":\\"derived-from\\""}\n`,
  })
  assert.deepEqual(await earlierSessions(program, folder, 'new'), ['old'])
  assert.deepEqual(await earlierSessions(program, folder, 'plain'), [])
  assert.deepEqual(await earlierSessions(program, folder, 'missing'), [])
})

// A session moved between folders leaves a transcript in each.
test('a session with two transcripts is read from both', async () => {
  const folder = claudeFolder({ '-work-a/new.jsonl': derived('new', 'old'), '-work-b/new.jsonl': derived('new', 'old', 'other') })
  assert.deepEqual((await earlierSessions(program, folder, 'new')).sort(), ['old', 'other'])
})

// Windows lets only some people make a link.
test('a projects folder that is a link is entered', { skip: process.platform === 'win32' && 'links are not everyone’s to make' }, async () => {
  const folder = claudeFolder({ '-work-a/new.jsonl': derived('new', 'old') })
  const other = freshFolder()
  symlinkSync(posix.join(folder, 'projects'), posix.join(other, 'projects'))
  assert.deepEqual(await earlierSessions(program, other, 'new'), ['old'])
})

// The form may change under the plugin; that must cost a question, not a prompt.
test('a line in another form names none, nor does a failure', async () => {
  for (const line of ['{"type":"derived-from"}', '{"type":"derived-from","sessions":[null,1,{"via":"fork"},{"id":7,"via":"fork"},{"id":"new","via":"fork"}]}', '{"type":"derived-from","sess']) {
    assert.deepEqual(await earlierSessions(program, claudeFolder({ '-w/new.jsonl': `${line}\n` }), 'new'), [], line)
  }
  assert.deepEqual(await earlierSessions(async () => Promise.reject(new Error('it is blocked')), '/x', 'new'), [])
})

// A person's fork leaves the session it came from as it was, to be opened again.
test('only a session that says it went on as this one ended so', async () => {
  const wentOn = (as: string) => `{"type":"user"}\n{"type":"continued-in","timestamp":"2026-12-22T12:00:00Z","sessionId":"x","continuedInSessionId":"${as}"}\n`
  const folder = claudeFolder({
    '-w/moved.jsonl': wentOn('new'),
    '-w/forked.jsonl': '{"type":"user"}\n',
    '-w/elsewhere.jsonl': wentOn('another'),
    '-w/quoting.jsonl': `{"type":"user","text":"new","note":{"type":"continued-in","continuedInSessionId":"new"}}\n`,
  })
  assert.deepEqual(await endedAs(program, folder, 'new', ['moved', 'forked', 'elsewhere', 'quoting', 'gone']), ['moved'])
  assert.deepEqual(await endedAs(async () => Promise.reject(new Error('it is blocked')), '/x', 'new', ['moved']), [])
})
