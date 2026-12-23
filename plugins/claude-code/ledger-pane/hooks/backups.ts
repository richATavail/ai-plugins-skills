/**
 * The copy of the ledger made before an upgrade, the one way back to an
 * older version of the plugin, which cannot open what a newer one wrote.
 * Its name carries everything known of it: the schema it holds and the day
 * it was made, so nothing else has to be kept, or can disagree. The ledger's
 * program makes and names it, since the host can neither keep one file from
 * replacing another nor close one to other people. The SQL is `store.ts`'s,
 * behind {@link LedgerFile}.
 */
import type { Program } from './program.ts'
import type { LedgerFile } from './store.ts'

/** What the copies are made, found, judged and deleted with. */
export type BackupTools = {
  program: Program
  /** Any database file, by its path. */
  database: (path: string) => LedgerFile
  /** What a folder holds, each by its name, a `file` or something else. */
  list: (folder: string) => Promise<readonly { name: string; kind: string }[]>
  /** Deletes a file; rejects when it is not there, or cannot be. */
  remove: (path: string) => Promise<void>
}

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
 * The names the program gives and no others, since whatever matches may be deleted:
 * `ledger-v3-2026-12-21.db`, `-2` and so on for another that day, and
 * `.<token>.part` after it until the copy has been checked.
 */
const COPY_NAME = /^ledger-v\d+-(\d{4})-(\d\d)-(\d\d)(?:-(\d+))?\.db(\.[0-9a-z]+\.part)?$/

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

/** The copies in the ledger's folder, in the order they were made. */
export async function listCopies(tools: BackupTools, folder: string): Promise<Copy[]> {
  return (await tools.list(folder))
    .flatMap(one => (one.kind === 'file' ? (readName(one.name) ?? []) : []))
    .sort((a, b) => a.madeOn.getTime() - b.madeOn.getTime() || a.nth - b.nth)
}

/**
 * Has the ledger in `folder` copied, still of schema `version`, and returns
 * the copy's name. Rejects, leaving nothing, when there is no sound copy to be
 * had, or another session has upgraded the ledger first.
 */
export async function keepCopy(tools: BackupTools, folder: string, version: number, at: Date): Promise<string> {
  const { name } = (await tools.program('copy', { database: `${folder}/ledger.db`, version, day: dayOf(at) })) as { name: string }

  return name
}

/**
 * Deletes those of `copies` made more than `days` ago, the time done items
 * are kept too, when the ledger is one that needs them no longer: sound, and
 * the one they were made from. A ledger holding nothing from before a copy
 * was made is a new one, begun when the old was lost, and the copy may be all
 * that is left. The ledger is read only when there is something to delete.
 * Each is tried whatever becomes of the others. Rejects when one is still
 * there afterward, saying why; one that another session deleted is not.
 */
export async function deleteExpired(tools: BackupTools, folder: string, copies: readonly Copy[], days: number, at: Date): Promise<void> {
  const expired = copies.filter(copy => expiresOn(copy, days) <= at)
  if (expired.length === 0) return
  const ledger = tools.database(`${folder}/ledger.db`)
  const oldest = await ledger.oldestRecord()
  const outlived = expired.filter(copy => oldest !== null && new Date(oldest) < copy.madeOn)
  if (outlived.length === 0) throw new Error('the ledger holds nothing from before its expired copies were made, so they are kept')
  if (!(await ledger.isSound())) throw new Error('the ledger is not sound, so its expired copies are kept')
  const failures = new Map<string, unknown>()
  for (const { name } of outlived) await tools.remove(`${folder}/${name}`).catch((error: unknown) => failures.set(name, error))
  if (failures.size === 0) return
  const stuck = (await tools.list(folder)).find(one => failures.has(one.name))
  if (stuck !== undefined) throw failures.get(stuck.name)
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
