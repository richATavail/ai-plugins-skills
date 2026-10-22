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
- **WebFetch**: the address in the URL.
- **Write / Edit**: a script holding both the address and HTTP code, which
  closes the write-then-run route.

MCP tools are not checked: a mail or calendar server takes addresses as its
ordinary arguments.

It matches spellings, so it stops the accidental case, not a determined one;
an egress proxy is the backstop.

## Which addresses

Git's `user.email`, for the working directory and globally, plus every
address in the `extra_emails` option, which every settings layer (user,
project, local, `--settings`, policy) may add to and none may remove:

```json
"pluginConfigs": {
  "email-guard": { "options": { "extra_emails": "a@example.org, b@example.net" } }
}
```

## Allowing one request

`/allow-email-once` lets the next refused request through. The agent cannot
type it.

## Known limits

The Write / Edit check reads every file the same way, so a document that
describes these patterns (this README, for one) is refused like a script
would be. Write such a file after `/allow-email-once`.

## Install

See [`../README.md`](../README.md).
