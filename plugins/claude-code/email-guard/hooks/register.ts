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
 * - Bash: a network client (curl, wget, httpie / xh, inline Python /
 *   Node / Ruby / Perl HTTP code) together with the address — literal,
 *   URL-encoded or base64 — or a way of fetching it (`git config
 *   user.email`, `%ae`, `$GIT_AUTHOR_EMAIL`, `$EMAIL`), unless the
 *   request carries credentials (an Authorization header, `-u`/`--user`,
 *   `gh api`).
 * - Bash, writing a file: a command that writes through `>`, `>>` or
 *   `tee` to anything but a document is held to the Write / Edit rule
 *   below, its whole text (a heredoc's body included) standing for the
 *   file's content. Copies, `sed -i` and interpreter-side writes are not
 *   seen.
 * - WebFetch: the address in the URL.
 * - Write / Edit: a script holding both the address and HTTP code, which
 *   closes the write-then-run route. A document (Markdown, plain text,
 *   reStructuredText, AsciiDoc) is read, not run, and is not checked.
 *
 * The guarded addresses are git's `user.email` (repository and global)
 * and every `extra_emails` any settings file names — user, project,
 * local, `--settings`, policy — under any key the plugin's options are
 * stored by, unioned, so no layer and no way of loading can drop one.
 *
 * MCP tools are not checked: a mail or calendar server takes addresses
 * as its ordinary arguments.
 *
 * This matches spellings, so it stops the accidental case, not a
 * determined one; an egress proxy is the backstop. The user can let one
 * request through with `/allow-email-once`, which the agent cannot type.
 */

/** A network client invoked from the shell. */
const NETWORK_COMMAND =
  /(^|[\s;|&(`$])(curl|wget|http|https|xh|aria2c|nc|ncat)(\s|$)|Invoke-WebRequest|Invoke-RestMethod|\b(python3?|node|deno|ruby|perl)\b[^\n]*(requests|urllib|http\.client|httpx|fetch\(|axios|Net::HTTP|open-uri|LWP|HTTP::Tiny)/

/** HTTP client code in a script being written. */
const NETWORK_CODE =
  /\b(requests\.(get|post|put|head|request|Session)|urllib\.request|http\.client|httpx\.|fetch\(|axios|reqwest|ureq::|Net::HTTP|open-uri|LWP::|HTTP::Tiny|curl|wget|URLSession|HttpClient|OkHttp)/

/** Ways of fetching the user's address instead of spelling it. */
const DERIVED =
  /git\s+(-C\s+\S+\s+)?config\s+(--(global|local|system)\s+)?(--get\s+)?user\.email|%a[eE]|%c[eE]|GIT_(AUTHOR|COMMITTER)_EMAIL|\$\{?EMAIL\b/

/** Credentials on the request: an authenticated call is out of scope. */
const AUTHENTICATED =
  /Authorization\s*:|(^|\s)(-u|--user)(\s|=)|--oauth2-bearer|--netrc|(^|[\s;|&])gh\s+api\b/i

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
 * duplication (`2>&1`, `>&2`) and not the null device. The target is
 * captured double-quoted, single-quoted or bare, in that order.
 */
const REDIRECT = /(?:^|[^0-9&>-])>>?\s*(?!&|\/dev\/null\b)(?:"([^"]+)"|'([^']+)'|([^\s"';|&()<>]+))/g

/** `tee` writing to one or more files; the arguments are captured. */
const TEE = /(?:^|[\s;|&(])tee\s+((?:-\S+\s+)*)([^;|&()<>\n]*)/g

/**
 * The files a shell command writes through redirection or `tee`, or
 * `undefined` when it writes none. A heredoc or `echo` body is part of
 * the command's text, so the text is what the file receives.
 */
export const writtenFiles = (command: string): string[] | undefined => {
  const targets = [
    ...[...command.matchAll(REDIRECT)].map(match => match[1] ?? match[2] ?? match[3] ?? ''),
    ...[...command.matchAll(TEE)].flatMap(match => (match[2] ?? '').trim().split(/\s+/)),
  ].filter(Boolean)

  return targets.length === 0 ? undefined : targets
}

/** Why a Bash command is refused, or undefined to let it run. */
export const commandVerdict = (command: string, emails: readonly string[]): string | undefined => {
  if (NETWORK_COMMAND.test(command)) {
    if (AUTHENTICATED.test(command)) return undefined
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

/** Why a WebFetch is refused, or undefined to let it run. */
export const urlVerdict = (url: string, emails: readonly string[]): string | undefined =>
  carried(url, emails) === undefined ? undefined : 'this URL carries your email address'

/** Why writing `text` into a file is refused, or undefined to let it be written. */
export const scriptVerdict = (text: string, emails: readonly string[]): string | undefined => {
  if (!NETWORK_CODE.test(text)) return undefined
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
  for (const argv of [
    ['git', 'config', '--get', 'user.email'],
    ['git', 'config', '--global', '--get', 'user.email'],
  ]) {
    const ran = await $.process.run(argv, { timeoutMs: 5_000 }).catch(() => undefined)
    const email = ran?.exitCode === 0 ? ran.stdout.trim().toLowerCase() : ''
    if (email.includes('@')) found.add(email)
  }
  known = { cwd, emails: [...found] }

  return known.emails
}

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

    return { text: 'The next request carrying your email address will run.' }
  })

  on('tool.call', async ($, e, next) => {
    let why: string | undefined
    if (e.tool === 'Bash') why = commandVerdict(e.command, await guarded($, extra))
    else if (e.tool === 'WebFetch') why = urlVerdict(e.url, await guarded($, extra))
    else if (e.tool === 'Write' && !isDocument(e.file_path)) why = scriptVerdict(e.content, await guarded($, extra))
    else if (e.tool === 'Edit' && !isDocument(e.file_path)) why = scriptVerdict(e.new_string, await guarded($, extra))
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
