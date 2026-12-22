/**
 * The copy of the ledger made before an upgrade, the one way back to an
 * older version of the plugin, which cannot open what a newer one wrote.
 * Its name carries everything known of it: the schema it holds and the day
 * it was made, so nothing else has to be kept, or can disagree. The SQL is
 * `store.ts`'s, behind {@link LedgerFile}.
 */
import type { CommandRunner } from '../types'
import type { LedgerFile } from './store.ts'

/** What the copies are made and deleted with: commands, and any database file by its path. */
export type BackupTools = { run: CommandRunner; database: (path: string) => LedgerFile }

/** A copy as its file's name describes it. */
export type Copy = {
  name: string
  /** Midnight, where the person is, as the day it was made began. */
  madeOn: Date
  /** Which of that day's copies it is, from 1. */
  nth: number
  /** Whether it was still being made: left so by a session that was stopped. */
  isPart: boolean
}

/**
 * The names given here and no others, since whatever matches may be deleted:
 * `ledger-v3-2026-12-21.db`, `-2` and so on for another that day, and
 * `.<token>.part` after it until the copy has been checked.
 */
const COPY_NAME = /^ledger-v\d+-(\d{4})-(\d\d)-(\d\d)(?:-(\d+))?\.db(\.[0-9a-z]+\.part)?$/

/** How many different copies one day may leave; past it something is wrong, and more would only fill the disk. */
const MOST_A_DAY = 20

/** Longer than anyone keeps a copy, and short enough that adding it to a date gives a date. */
export const LONGEST_KEPT_DAYS = 36_500

const two = (value: number): string => String(value).padStart(2, '0')

/** A day as the names write it, the person's own rather than UTC's. */
const dayOf = (at: Date): string => `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`

const readName = (name: string): Copy | null => {
  const match = COPY_NAME.exec(name)

  return match === null
    ? null
    : {
        name,
        madeOn: new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3])),
        nth: Number(match[4] ?? 1),
        isPart: match[5] !== undefined,
      }
}

/** The first day a copy is no longer kept, when copies are kept `days` full days after the one they were made on. */
const expiresOn = (copy: Copy, days: number): Date => {
  const { madeOn } = copy

  return new Date(madeOn.getFullYear(), madeOn.getMonth(), madeOn.getDate() + Math.min(Math.ceil(days), LONGEST_KEPT_DAYS) + 1)
}

/** Runs a command that must succeed. */
const mustRun = async (tools: BackupTools, folder: string, argv: readonly string[]): Promise<void> => {
  const ran = await tools.run(argv, folder)
  if (ran.exitCode !== 0) throw new Error(ran.stderr.trim() || `${argv[0]} exited ${ran.exitCode}`)
}

/** Every name in the folder, or a rejection: a list cut short could leave out a name that is taken. */
const namesIn = async (tools: BackupTools, folder: string): Promise<string[]> => {
  // GNU ls puts names in quotes where the person's environment asks it to.
  const ran = await tools.run(['ls', '-1A', folder], folder, { QUOTING_STYLE: 'literal' })
  if (ran.exitCode !== 0) throw new Error(ran.stderr.trim() || `ls exited ${ran.exitCode}`)
  if (ran.isStdoutTruncated === true) throw new Error(`${folder} holds too many files to list`)

  return ran.stdout.split('\n')
}

/** The copies in the ledger's folder, in the order they were made. */
export async function listCopies(tools: BackupTools, folder: string): Promise<Copy[]> {
  return (await namesIn(tools, folder))
    .flatMap(name => readName(name) ?? [])
    .sort((a, b) => a.madeOn.getTime() - b.madeOn.getTime() || a.nth - b.nth)
}

/** Unlike any other session's, which may be copying at the same moment. */
const token = (): string => `${Date.now().toString(36)}${Math.floor(Math.random() * 1e9).toString(36)}`

/**
 * Copies the ledger in `folder`, of schema `version`, and returns the copy's
 * name. It is made under a name of its own, and gets its lasting one only
 * once it is known to be sound and still of that version, since another
 * session may have upgraded the ledger first. Rejects, leaving nothing, when
 * there is no such copy to be had.
 */
export async function keepCopy(tools: BackupTools, folder: string, version: number, at: Date): Promise<string> {
  const stem = `ledger-v${version}-${dayOf(at)}`
  const part = `${stem}.db.${token()}.part`
  try {
    await tools.database(`${folder}/ledger.db`).copyTo(`${folder}/${part}`)
    // It holds what the ledger does, which may be closed to other people.
    // Some disks refuse this, and then the folder's own mode has to do.
    await tools.run(['chmod', '600', `${folder}/${part}`], folder).catch(() => undefined)
    await mustBeGood(tools.database(`${folder}/${part}`), version)

    return await settle(tools, folder, stem, part, version)
  } catch (error) {
    // The reason the copy failed is the one to give, not that of the tidying.
    await tools.run(['rm', '-f', `${folder}/${part}`], folder).catch(() => undefined)
    throw error
  }
}

/**
 * Gives a finished copy the first name free that day. One already there is
 * not replaced (but by a session copying the same ledger, in the instant
 * between `mv -n` looking and moving): it may be of another ledger, from before the person went
 * back and upgraded again. When it is the same to the byte, as when sessions
 * start together, one is enough. Only a copy seen in its place and read
 * there counts, whatever the commands said, since the upgrade follows.
 */
async function settle(tools: BackupTools, folder: string, stem: string, part: string, version: number): Promise<string> {
  for (let nth = 1; nth <= MOST_A_DAY; nth += 1) {
    const name = nth === 1 ? `${stem}.db` : `${stem}-${nth}.db`
    let names = await namesIn(tools, folder)
    let refusal = ''
    if (!names.includes(name)) {
      // -n, for a session that takes the name in between.
      refusal = (await tools.run(['mv', '-n', `${folder}/${part}`, `${folder}/${name}`], folder)).stderr.trim()
      names = await namesIn(tools, folder)
    }
    if (!names.includes(part)) {
      if (!names.includes(name)) throw new Error(refusal || 'the copy was lost while it was being named')
      await mustBeGood(tools.database(`${folder}/${name}`), version)
      return name
    }
    if (!names.includes(name)) throw new Error(refusal || 'the copy could not be named')
    if (await isSame(tools, folder, part, name)) {
      await mustRun(tools, folder, ['rm', '-f', `${folder}/${part}`])
      return name
    }
  }
  throw new Error(`there are ${MOST_A_DAY} copies from today already`)
}

/** Whether two files are the same to the byte; where that cannot be told, they are kept as two. */
const isSame = async (tools: BackupTools, folder: string, one: string, other: string): Promise<boolean> => {
  try {
    return (await tools.run(['cmp', '-s', `${folder}/${one}`, `${folder}/${other}`], folder)).exitCode === 0
  } catch {
    // No cmp on this system.
    return false
  }
}

/** Rejects unless a copy is sound and still holds the schema it was made for. */
const mustBeGood = async (copy: LedgerFile, version: number): Promise<void> => {
  if (!(await copy.isSound())) throw new Error('the copy is not sound')
  const copied = await copy.version()
  if (copied !== version) throw new Error(`the copy has schema ${copied}, not ${version}`)
}

/**
 * Deletes those of `copies` made more than `days` ago, the time done items
 * are kept too, when the ledger is one that needs them no longer: sound, and
 * the one they were made from. A ledger holding nothing from before a copy
 * was made is a new one, begun when the old was lost, and the copy may be all
 * that is left. The ledger is read only when there is something to delete.
 * Rejects when none of the copies due to go could be deleted, saying why.
 */
export async function deleteExpired(tools: BackupTools, folder: string, copies: readonly Copy[], days: number, at: Date): Promise<void> {
  const expired = copies.filter(copy => expiresOn(copy, days) <= at)
  if (expired.length === 0) return
  const ledger = tools.database(`${folder}/ledger.db`)
  const oldest = await ledger.oldestRecord()
  const outlived = expired.filter(copy => oldest !== null && new Date(oldest) < copy.madeOn)
  if (outlived.length === 0) throw new Error('the ledger holds nothing from before its expired copies were made, so they are kept')
  if (!(await ledger.isSound())) throw new Error('the ledger is not sound, so its expired copies are kept')
  await mustRun(tools, folder, ['rm', '-f', ...outlived.map(copy => `${folder}/${copy.name}`)])
}

/**
 * The newest copy made today and the last day it is kept, or null: every
 * session that starts that day can say so, since the one that upgraded may
 * have had no one at it.
 */
export function copyOfToday(copies: readonly Copy[], days: number, at: Date): { name: string; keptUntil: Date } | null {
  const today = dayOf(at)
  const made = copies.filter(copy => !copy.isPart && dayOf(copy.madeOn) === today).at(-1)
  if (made === undefined) return null
  const gone = expiresOn(made, days)

  return { name: made.name, keptUntil: new Date(gone.getFullYear(), gone.getMonth(), gone.getDate() - 1) }
}
