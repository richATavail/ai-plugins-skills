import type { EngineInterface, PluginOptions, Register } from 'claude-code'

/**
 * Keeps the user's email address out of unauthenticated outbound requests
 * an agent makes, unless the user allows one.
 *
 * Why: crates.io's crawler policy asks for contact details in the
 * User-Agent, so a helpful agent puts the user's address there. The
 * address then leaves the machine to a service the user never chose to
 * identify themselves to.
 *
 * What it checks, in every loop (main, subagents, workflow agents):
 * - Bash, PowerShell, Monitor: a network client (curl, wget, httpie /
 *   xh, PowerShell's web commands, inline Python / Node / Ruby / Perl
 *   HTTP code) together with the address — literal, URL-encoded or
 *   base64 — or a way of fetching it (`git config user.email`,
 *   `%ae`, `$GIT_AUTHOR_EMAIL`, `$EMAIL`), unless the request carries
 *   credentials (an Authorization header, the client's `-u`/`--user`,
 *   PowerShell's `-Credential`, `-Token` or `-UseDefaultCredentials`,
 *   `gh api`).
 * - The same tools, writing a file: a command that writes through `>`,
 *   `>>`, `tee` or PowerShell's `Set-Content` and its like to anything
 *   but a document is held to the Write / Edit rule below, its whole
 *   text (a heredoc's body included) standing for the file's content.
 *   Copies, `sed -i`, `New-Item -Value` and interpreter-side writes are
 *   not seen.
 * - WebFetch, and a WebSocket that Monitor opens: the address in the URL.
 * - Write / Edit: a script holding both the address and HTTP code, which
 *   closes the write-then-run route. A document (Markdown, plain text,
 *   reStructuredText, AsciiDoc) is read, not run, and is not checked.
 * - NotebookEdit: a code cell, by the Write / Edit rule.
 *
 * The guarded addresses are git's `user.email` (repository and global)
 * and every `extra_emails` any settings file names — user, project,
 * local, `--settings`, policy — under any key the plugin's options are
 * stored by, unioned, so no layer and no way of loading can drop one.
 *
 * Claude Code's own `cc-plugin-privacy` refuses the address where it says
 * who is calling, in MCP tools and in scripts as they are run too. This
 * plugin is for what that one lets through: the address anywhere in a
 * request, and addresses the user adds.
 *
 * MCP tools are not checked: a mail or calendar server takes addresses
 * as its ordinary arguments.
 *
 * This matches spellings, so it stops the accidental case, not a
 * determined one; an egress proxy is the backstop. The user can let one
 * request through with `/allow-email-once`, which the agent cannot type.
 */

/** PowerShell's web commands, which it finds in any letter case. */
const POWERSHELL_CLIENT = 'Invoke-WebRequest|Invoke-RestMethod|Start-BitsTransfer|iwr|irm'

/**
 * Where a command begins: a line's start, after a separator or an opening
 * bracket, or after the `=` of a PowerShell variable; then the words that
 * run another command and the variables set for it. Lengths are bounded here and below, so that one
 * long word is not read again from each of its characters.
 */
const COMMAND_START =
  /(?:^|[\n;|&({`!]|\$[\w:]{1,60}[ \t]{0,9}=)[ \t]{0,99}(?:&[ \t]{0,9})?(?:(?:sudo|env|time|exec|nohup|command|xargs|\w{1,60}=\S{0,99})[ \t]{1,9}){0,3}/
    .source

/** The quote that opens a command handed to a shell: `ssh host "`, `powershell "`, `su -c "`. */
const SHELL_QUOTE =
  /(?:\b(?:bash|sh|zsh|cmd|powershell|pwsh|ssh|wsl|eval|iex|Invoke-Expression|Start-Process)\b[^\n"'|;&]{0,200}|\s-\w{0,9}c(?:ommand)?\s{1,9})["']\s{0,9}/
    .source

/**
 * A web client where a shell would run it. Its bare name counts after any
 * space, since words of all kinds come before a command (`if ! curl`). With
 * a folder before it, it counts only where a command begins: elsewhere such
 * a path is an argument (`git add internal/http`).
 */
const CLIENT = new RegExp(
  `(?:(?:^|[\\s;|&({\`!]|\\$[\\w:]{1,60}=|${SHELL_QUOTE})` +
    `|(?:${COMMAND_START}|${SHELL_QUOTE})(?:[^\\s"'\`;|&(){}]{0,260}[\\\\/]|["'][^"'\\n]{0,260}[\\\\/]))` +
    `(?:(?:${POWERSHELL_CLIENT})|(?<unix>curl|wget|https?|xh|aria2c|nc|ncat)(?<exe>\\.exe)?)(?=[\\s"']|$)`,
  'gi',
)

/** HTTP libraries of the interpreters below. */
const LIBRARY = /requests|urllib|http\.client|httpx|fetch\(|axios|Net::HTTP|open-uri|LWP|HTTP::Tiny/

/** An interpreter with a library on its line. */
const INLINE_CODE = new RegExp(`(?<![\\w.-])(?:py|python[\\d.]*|node|deno|ruby|perl)\\b[^\\n]*(?:${LIBRARY.source})`)

/** An interpreter that is handed its code: by an option, a heredoc or a pipe (`python -`). */
const HANDED_CODE =
  /(?<![\w.-])(?:py|python[\d.]*|node|deno|ruby|perl)(?:\.exe)?\b[^\n]*(?:\s-[a-zA-Z]*[ce]\b|\s-(?=\s|$)|\seval\s|<<)/

/** .NET's web clients, as PowerShell makes them. */
const DOTNET_CLIENT = /\bNet\.(?:WebClient|Http\.HttpClient)\b/i

/**
 * Whether `command` sends something over the network. A Unix client counts
 * in lower case or with `.exe`: HTTP and Curl are words of plain text too.
 */
const isRequest = (command: string): boolean =>
  [...command.matchAll(CLIENT)].some(({ groups }) => {
    const unix = groups?.unix
    return unix === undefined || groups?.exe !== undefined || unix === unix.toLowerCase()
  }) ||
  INLINE_CODE.test(command) ||
  (HANDED_CODE.test(command) && LIBRARY.test(command)) ||
  DOTNET_CLIENT.test(command)

/** HTTP client code in a script being written. */
const NETWORK_CODE =
  /\b(requests\.(get|post|put|head|request|Session)|urllib\.request|http\.client|httpx\.|fetch\(|axios|reqwest|ureq::|Net::HTTP|open-uri|LWP::|HTTP::Tiny|curl|wget|URLSession|HttpClient|OkHttp)/

/** PowerShell's web commands in a script, in any letter case. */
const POWERSHELL_CODE = new RegExp(`\\b(?:${POWERSHELL_CLIENT}|Net\\.WebClient)\\b`, 'i')

/** Ways of fetching the user's address instead of spelling it. */
const DERIVED =
  /git(\.exe)?\s+(-C\s+("[^"]*"|'[^']*'|\S+)\s+)?config\s+((--(global|local|system|get)|get)\s+)*user\.email|%a[eE]|%c[eE]|GIT_(AUTHOR|COMMITTER)_EMAIL|\$\{?([eE][nN][vV]:)?EMAIL\b/

/**
 * Credentials on the request: an authenticated call is out of scope. A
 * header counts wherever it stands, since scripts set it ahead of the call.
 */
const AUTHENTICATED = /\bAuthorization["']?\]?\s*[:=,]|--oauth2-bearer|--netrc|(^|[\s;|&])gh\s+api\b/i

/**
 * What may stand between a client and its option in one command: anything
 * up to a `;`, `|`, `&` or newline that is not quoted, in braces or
 * continued on the next line.
 */
const SAME_COMMAND = /(?:"[^"]*"|'[^']*'|\{[^{}]*\}|[\\`]\r?\n|[^;|&\n"'{])*?/.source

/**
 * A client's own `-u` or `--user`. Case matters, as `wget -U` sets a
 * User-Agent, and so does the command, as `sort -u` is no sign-in.
 */
const SIGNED_IN = new RegExp(`\\b(?:curl|wget|https?|xh)(?:\\.exe)?["']?\\s${SAME_COMMAND}(?<=\\s)(?:-u|--user)[\\s=]`)

/** The credentials of PowerShell's web commands. */
const POWERSHELL_SIGNED_IN = new RegExp(
  `\\b(?:${POWERSHELL_CLIENT})\\s${SAME_COMMAND}(?<=\\s)-(?:Credential|Token|UseDefaultCredentials)\\b`,
  'i',
)

/**
 * Prose formats no interpreter runs. Writing one cannot set up a later
 * request, and a document describing the guarded patterns (this plugin's
 * own README) holds the same words a script would. Every other file,
 * extensionless ones included, is checked: a script needs no extension
 * to be run.
 */
const DOCUMENT = /\.(md|markdown|txt|rst|adoc)$/i

/** Whether the file at `path` is a document, which the write check skips. */
export const isDocument = (path: string): boolean => DOCUMENT.test(path)

/** The spellings an address takes on the wire: as typed, URL-encoded, base64. */
export const forms = (email: string): string[] => {
  const lower = email.toLowerCase()
  const found = [lower, encodeURIComponent(lower)]
  try {
    found.push(btoa(email), btoa(lower))
  } catch {
    // btoa refuses non-Latin-1 addresses; the plain forms still apply.
  }

  return [...new Set(found)]
}

/** Which guarded address, if any, `text` carries in one of its forms. */
export const carried = (text: string, emails: readonly string[]): string | undefined => {
  const lower = text.toLowerCase()
  return emails.find(email =>
    forms(email).some(form => lower.includes(form.toLowerCase()) || text.includes(form)),
  )
}

/**
 * A shell redirection to a file: `>` or `>>`, not a descriptor
 * duplication (`2>&1`, `>&2`) and not a null device. The target is
 * captured double-quoted, single-quoted or bare, in that order.
 */
const REDIRECT = /(?:^|[^0-9&>-])>>?\s*(?!&|\/dev\/null\b|\$null\b)(?:"([^"]+)"|'([^']+)'|([^\s"';|&()<>]+))/g

/** `tee` writing to one or more files; the arguments are captured. */
const TEE = /(?:^|[\s;|&(])tee\s+((?:-\S+\s+)*)([^;|&()<>\n]*)/g

/** PowerShell's commands that write a file; the arguments are captured. */
const CMDLET_WRITE = /(?:^|[\s;|&({])(?:Set-Content|Add-Content|Out-File|Tee-Object)\b((?:`\r?\n|[^;|\n])*)/gi

/** The file among those arguments: named by an option, or else the first word. */
const CMDLET_FILE = [
  /\s-(?:LiteralPath|FilePath|Path)[\s:]+(?:"([^"]+)"|'([^']+)'|([^\s"']+))/i,
  /^\s+(?!-)(?:"([^"]+)"|'([^']+)'|([^\s"']+))/,
]

/** Stands for a file whose name was not found: it is no document. */
const UNNAMED = '(unnamed)'

/** The file a PowerShell command writes, from its arguments. */
const cmdletFile = (args: string): string => {
  const line = args.replace(/`\r?\n/g, ' ')
  const found = CMDLET_FILE.map(pattern => line.match(pattern)).find(match => match !== null)

  return found?.[1] ?? found?.[2] ?? found?.[3] ?? UNNAMED
}

/**
 * The files a shell command writes through redirection, `tee` or
 * PowerShell's commands, or `undefined` when it writes none. A heredoc or
 * `echo` body is part of the command's text, so the text is what the file
 * receives.
 */
export const writtenFiles = (command: string): string[] | undefined => {
  const targets = [
    ...[...command.matchAll(REDIRECT)].map(match => match[1] ?? match[2] ?? match[3] ?? ''),
    ...[...command.matchAll(TEE)].flatMap(match => (match[2] ?? '').trim().split(/\s+/)),
    ...[...command.matchAll(CMDLET_WRITE)].map(match => cmdletFile(match[1] ?? '')),
  ].filter(Boolean)

  return targets.length === 0 ? undefined : targets
}

/** Why a shell command is refused, or undefined to let it run. */
export const commandVerdict = (command: string, emails: readonly string[]): string | undefined => {
  if (isRequest(command)) {
    if ([AUTHENTICATED, SIGNED_IN, POWERSHELL_SIGNED_IN].some(sign => sign.test(command))) return undefined
    if (carried(command, emails) !== undefined) return 'this command sends your email address over the network'
    if (DERIVED.test(command)) return 'this command fetches your email address and sends it over the network'

    return undefined
  }
  const written = writtenFiles(command)
  if (written === undefined || written.every(isDocument)) return undefined

  return scriptVerdict(command, emails) === undefined
    ? undefined
    : 'this command writes a file that would send your email address over the network when run'
}

/** Why asking for a URL is refused, or undefined to let it run. */
export const urlVerdict = (url: string, emails: readonly string[]): string | undefined =>
  carried(url, emails) === undefined ? undefined : 'this URL carries your email address'

/** Why writing `text` into a file is refused, or undefined to let it be written. */
export const scriptVerdict = (text: string, emails: readonly string[]): string | undefined => {
  if (!NETWORK_CODE.test(text) && !POWERSHELL_CODE.test(text)) return undefined
  if (carried(text, emails) !== undefined || DERIVED.test(text)) {
    return 'this file would send your email address over the network when run'
  }

  return undefined
}

/** The addresses named in the `extra_emails` option. */
export const configured = (options: PluginOptions): string[] => {
  const raw = options.extra_emails
  return typeof raw === 'string' ? raw.split(',').map(one => one.trim()).filter(Boolean) : []
}

/**
 * The settings sources, read one by one. The engine's own merge takes
 * `pluginConfigs` whole from the highest source holding it, so a project
 * that configures any mod would hide the user's `extra_emails` from the
 * `options` this module is handed; reading each source itself closes that.
 */
export const SOURCES = ['user', 'project', 'local', 'flag', 'policy'] as const

/**
 * Whether a `pluginConfigs` key holds this plugin's options. The key
 * depends on how the plugin is loaded: `email-guard` (or
 * `email-guard@inline`) from a plugin folder, `email-guard@<marketplace>`
 * when installed from a marketplace. Every spelling counts, so moving the
 * plugin from one way of loading to the other never drops an address.
 */
export const isOwnKey = (key: string): boolean => key === 'email-guard' || key.startsWith('email-guard@')

/**
 * Every `extra_emails` address any settings layer names under any of the
 * plugin's keys ({@link isOwnKey}), unioned. A guard only ever widens: a
 * project may add an address, never drop one the user guards everywhere.
 */
export const extraFrom = (layers: readonly unknown[]): string[] =>
  layers.flatMap(layer => {
    const configs =
      (layer as { pluginConfigs?: Record<string, { options?: PluginOptions }> } | undefined)?.pluginConfigs ?? {}
    return Object.entries(configs).flatMap(([key, config]) =>
      isOwnKey(key) && config.options !== undefined ? configured(config.options) : [],
    )
  })

/**
 * Guarded addresses, read once per turn and working directory: a
 * repository can set its own `user.email`, and a settings edit applies
 * from the next turn.
 */
let known: { cwd: string; emails: string[] } | undefined

/** What git last gave for the shell's folder, `''` for none. */
let lastHere = ''

/**
 * What git answers in `cwd`, or without one in the shell's folder: `''` when it
 * has nothing to say, and undefined when it did not run or was stopped.
 */
async function gitSays($: EngineInterface, args: readonly string[], cwd?: string): Promise<string | undefined> {
  const where = cwd === undefined ? {} : { cwd }
  const ran = await $.process.run(['git', ...args], { ...where, timeoutMs: 5_000 }).catch(() => undefined)
  if (ran === undefined) return undefined

  return ran.exitCode === 0 ? ran.stdout.trim().toLowerCase() : ''
}

/**
 * The addresses to guard: git's `user.email` as the working directory
 * resolves it (repository, then global), the global one too, the
 * `extra_emails` of every settings layer, and the `options` the engine
 * handed over.
 */
async function guarded($: EngineInterface, extra: readonly string[]): Promise<string[]> {
  const cwd = await $.session.cwd()
  if (known?.cwd === cwd) return known.emails
  const layers = await Promise.all(SOURCES.map(source => $.settings.read({ source }).catch(() => ({}))))
  const found = new Set([...extra, ...extraFrom(layers)].map(one => one.toLowerCase()))
  // Git does not start in a folder that was deleted, as a removed worktree is.
  // The address it gave last is guarded on then.
  lastHere = (await gitSays($, ['config', '--get', 'user.email'])) ?? lastHere
  // This one is the same from anywhere, so it is asked where a folder is sure to be.
  const everywhere = await gitSays($, ['config', '--global', '--get', 'user.email'], $.plugin.root)
  for (const email of [lastHere, everywhere]) if (email?.includes('@')) found.add(email)
  known = { cwd, emails: [...found] }

  return known.emails
}

/** The tools that hand a command to a shell. PowerShell is there on Windows. */
const SHELL_TOOLS: readonly string[] = ['Bash', 'PowerShell', 'Monitor']

/** The command a tool call runs in a shell, or undefined when it runs none. */
const shellCommand = ({ tool, command }: { tool: string; command?: unknown }): string | undefined =>
  SHELL_TOOLS.includes(tool) && typeof command === 'string' ? command : undefined

/** The refusal the model reads, naming the rule and the one way through. */
const refusal = (why: string) =>
  [
    `email-guard: ${why}, and the user has not allowed that.`,
    'Leave the address out (a User-Agent can name the tool alone, without contact details),',
    'or stop and ask the user, who can allow one request with /allow-email-once.',
    'Do not encode, split or reconstruct the address to get past this check.',
  ].join(' ')

export const register: Register = (on, options) => {
  const extra = configured(options)

  /** One request the user allowed; spent by the next refusal it overrides. */
  let isAllowed = false

  on('session.start', async ($, e, next) => {
    await $.command.register({
      name: 'allow-email-once',
      description: 'Let the next request carrying your email address through once',
    })

    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    known = undefined

    return next(e)
  })

  on('command.run', { command: 'allow-email-once' }, async () => {
    isAllowed = true

    return {
      text:
        'email-guard will let the next request carrying your email address through. ' +
        'Claude Code’s own privacy plugin may still refuse it: then run the command yourself, with ! before it.',
    }
  })

  on('tool.call', async ($, e, next) => {
    let why: string | undefined
    const command = shellCommand(e)
    if (command !== undefined) why = commandVerdict(command, await guarded($, extra))
    else if (e.tool === 'Monitor' && e.ws !== undefined) why = urlVerdict(e.ws.url, await guarded($, extra))
    else if (e.tool === 'WebFetch') why = urlVerdict(e.url, await guarded($, extra))
    else if (e.tool === 'Write' && !isDocument(e.file_path)) why = scriptVerdict(e.content, await guarded($, extra))
    else if (e.tool === 'Edit' && !isDocument(e.file_path)) why = scriptVerdict(e.new_string, await guarded($, extra))
    else if (e.tool === 'NotebookEdit' && e.cell_type !== 'markdown' && e.edit_mode !== 'delete')
      why = scriptVerdict(e.new_source, await guarded($, extra))
    if (why === undefined) return next(e)
    if (!isAllowed) {
      $.ui.toast(`email-guard refused ${e.tool}: ${why}`)
      return { deny: refusal(why) }
    }
    isAllowed = false
    $.ui.toast('email-guard: one request allowed')

    return next(e)
  })
}
