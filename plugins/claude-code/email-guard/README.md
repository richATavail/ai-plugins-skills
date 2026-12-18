# email-guard

Refuses a request an agent makes that would send your email address to an
unauthenticated URL, unless you let that one request through.

The case it was written for: crates.io's crawler policy asks for contact
details in the User-Agent, so a helpful agent puts your address there, and
the address leaves the machine to a service you never chose to identify
yourself to.

## What it checks

In every loop (the main one, subagents, workflow agents):

- **Bash**: a network client (curl, wget, httpie / xh, inline Python / Node
  / Ruby / Perl HTTP code) together with the address, whether literal,
  URL-encoded or base64, or a way of fetching it (`git config user.email`,
  `%ae`, `$GIT_AUTHOR_EMAIL`, `$EMAIL`). A request carrying credentials (an
  Authorization header, `-u` / `--user`, `gh api`) is out of scope.
- **Bash, writing a file**: a command that writes through `>`, `>>` or
  `tee` to anything but a document is held to the Write / Edit rule below,
  its whole text (a heredoc's body included) standing for the file's
  content. Copies, `sed -i` and writes made from inside an interpreter are
  not seen.
- **WebFetch**: the address in the URL.
- **Write / Edit**: a script holding both the address and HTTP code, which
  closes the write-then-run route. Documents (`.md`, `.markdown`, `.txt`,
  `.rst`, `.adoc`) are read, not run, and are not checked; every other file
  is, extensionless ones included.

MCP tools are not checked: a mail or calendar server takes addresses as its
ordinary arguments.

It matches spellings, so it stops the accidental case, not a determined one;
an egress proxy is the backstop.

## Which addresses

Git's `user.email`, for the working directory and globally, is always
guarded. To guard more addresses, list them in the plugin's
`extra_emails` option, separated by commas.

### Setting them from Claude Code

Run `/plugin`, open email-guard from the installed plugins, and edit its
options. Claude Code saves what you enter in your user settings,
`~/.claude/settings.json`:

```json
"pluginConfigs": {
  "email-guard@plugins-skills": {
    "options": { "extra_emails": "a@example.org, b@example.net" }
  }
}
```

The change takes effect at the next session start or after
`/reload-plugins`.

### Setting them by hand

You can also write the same block into any settings layer: user
(`~/.claude/settings.json`), project (`.claude/settings.json`), local
(`.claude/settings.local.json`), a `--settings` file, or managed policy.
The guarded set is the union of every layer, so a layer can add
addresses but can't remove any that another layer names.

Claude Code keys a plugin's options by how it is loaded:
`email-guard@<marketplace>` when installed from a marketplace (as
above, from this repository's `plugins-skills` marketplace), and
`email-guard` when loaded from a plugin folder. Addresses under either
key are guarded.

## Allowing one request

`/allow-email-once` lets the next refused request through. The agent cannot
type it.

## Install

Install from GitHub, no clone needed:

```bash
claude plugin install email-guard --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install email-guard --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. Update it with
`claude plugin update email-guard@plugins-skills`.

The install name is `email-guard@plugins-skills`: the marketplace is
`plugins-skills`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout.
