/**
 * How a folder is named. Claude Code names one on Windows `C:\work\app`, git
 * `C:/work/app`, and a person either, so the ledger keeps git's way for all of
 * them: with two, one folder would be two projects. The ledger's program
 * writes to the same file and follows the same rule, which the shared cases
 * hold both to.
 */

/** A path of Windows' own as git writes it: `C:/work`, or `//server/share` for a shared folder. */
export const windowsPath = (path: string): string => {
  // The long form, which following links gives.
  const plain = (path.startsWith('\\\\?\\UNC\\') ? `\\\\${path.slice(8)}` : path.replace(/^\\\\\?\\/, ''))
    .replaceAll('\\', '/')
    .replace(/(?<=.)\/+$/, '')
  // A drive's top is the one folder whose path ends in a slash.
  const whole = /^[a-z]:$/i.test(plain) ? `${plain}/` : plain

  // The same drive is given in either case.
  return whole.replace(/^[a-z](?=:)/, drive => drive.toUpperCase())
}

/** Whether a path leads to the same place from anywhere, on either system: `/work`, `C:\work` or `//server/share`. */
export const isWholePath = (path: string): boolean => /^(?:[a-z]:)?[\\/]/i.test(path)
