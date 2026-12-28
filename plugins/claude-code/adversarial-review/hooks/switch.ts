/**
 * Turning the reviews off altogether. Claude Code refuses to turn a plugin off
 * that another needs, so the plugin has a switch of its own: a file that is
 * there while they are off. foreman reads and sets the same one, and neither
 * needs the other for it.
 */

/** The file, in the person's home folder. */
export const SWITCH_FILE = '.claude/adversarial-review/off'

/** What the person typed after `/review-pane` asks for: on, off, or nothing about it. */
export const switchIn = (args: string): 'on' | 'off' | null => {
  const word = args.trim().toLowerCase()

  return word === 'on' || word === 'off' ? word : null
}

/** What `/review-pane` says while the reviews are off. */
export const OFF_WORDS = 'The reviews are turned off: Claude has no tools for them, and follows none. /review-pane on turns them on. What was reviewed is all there.'

/** What is said once they were turned on or off; `areOffHere` is whether this session goes without them. */
export const switchedWords = (to: 'on' | 'off', areOffHere: boolean): string => {
  if (to === 'off') {
    return areOffHere
      ? OFF_WORDS
      : 'The reviews are off from the next session on, and in this one after /reload-plugins. No review is deleted. /review-pane on turns them on again.'
  }

  return areOffHere ? 'The reviews are on from the next session on, and in this one after /reload-plugins.' : 'The reviews are on.'
}
