/**
 * Turning the ledger off altogether. Claude Code refuses to turn a plugin off
 * that another needs, so the plugin has a switch of its own: a file that is
 * there while it is off. foreman reads and sets the same one, and neither needs
 * the other for it.
 */

/** The file, in the ledger's folder. */
export const SWITCH_FILE = 'off'

/** What the person typed after `/ledger` asks for: on, off, or nothing about it. */
export const switchIn = (args: string): 'on' | 'off' | null => {
  const word = args.trim().toLowerCase()

  return word === 'on' || word === 'off' ? word : null
}

/** What `/ledger` says while the ledger is off. */
export const OFF_WORDS =
  'The ledger is turned off: nothing is recorded, and Claude knows nothing of it. /ledger on turns it on. What was recorded is all there.'

/** What is said once it was turned on or off; `isOffHere` is whether this session goes without it. */
export const switchedWords = (to: 'on' | 'off', isOffHere: boolean): string => {
  if (to === 'off') {
    return isOffHere
      ? OFF_WORDS
      : 'The ledger is off from the next session on, and in this one after /reload-plugins. Nothing recorded is deleted. /ledger on turns it on again.'
  }

  return isOffHere
    ? 'The ledger is on from the next session on, and in this one after /reload-plugins. What happened while it was off was not recorded.'
    : 'The ledger is on.'
}
