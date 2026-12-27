/**
 * How a folder is named. Claude Code names one on Windows `C:\work\app`, git
 * and the plugin's program `C:/work/app`, which is kept on every system.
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
