# email-guard beside the built-in privacy plugin, and on Windows

Status: approved by the person, 2026-12-24 (D-3RX0, D-28HQ).

## Intent

`email-guard` keeps the person's address out of requests that carry no credentials. It was
written on a Mac and reads the commands of the `Bash` tool alone, so on Windows what Claude
runs with `PowerShell` passes unread. Meanwhile Claude Code (2.1.317) gained a plugin of its
own, `cc-plugin-privacy`, that covers part of the same ground. This says what each is for,
and closes the gaps in ours.

## What the built-in plugin does

Read in its published source (`mods/privacy` in `anthropics/claude-code`, 2026-12-03); an
installed version may differ.

| | Built-in | `email-guard` 0.1.0 |
|---|---|---|
| The address as a client's identity (User-Agent, `From`) | Yes | Yes |
| The address in a URL that WebFetch asks for | Yes | Yes |
| `PowerShell`, `Monitor`, `NotebookEdit` | Yes | No |
| MCP tools | As an identity | No |
| A script that a command names | Mostly | Only as it is written |
| The address in a shell request's body or URL | No | Yes |
| Addresses the person adds | No | Yes |
| base64 | No | Yes |
| Git's address of a worktree or by `includeIf` | No | Yes |

## Goals

- What a person on Windows runs is guarded as on macOS and Linux.
- `email-guard` keeps to what the built-in plugin lets through on purpose: the address
  anywhere in a request without credentials, and addresses the person adds.
- Fewer refusals of commands that only mention a web command.

## Non-goals

- MCP tools, and reading a script when it is run: the built-in plugin's.
- Stopping an agent that means to get past it. It matches spellings; it has no parser.
- Overruling the built-in plugin's refusal.

## Approaches

1. **Keep it for what the built-in one lets through, and extend it** (chosen). Two plugins
   may refuse one request, each in its own words.
2. Retire it. Simplest, and enough for a User-Agent; loses bodies, URLs in the shell and
   added addresses.
3. A complete guard of its own. Repeats what Claude Code's makers keep up already.

## The rules

**Tools.** `PowerShell` and `Monitor`'s `command` are held to the rule for `Bash`; `Monitor`'s
`ws.url` to the rule for WebFetch. `NotebookEdit`'s `new_source` is held to the rule for Write,
except in a cell given as `markdown`, and when a cell is deleted.

**What counts as a web command.** Those known today, and `iwr`, `irm`, `Invoke-WebRequest`,
`Invoke-RestMethod` and `Start-BitsTransfer`, in any letter case. The Unix ones count in lower
case or with `.exe`: HTTP and Curl are also plain words.

- The bare name counts after any space, separator or opening bracket, after `$name=`, and
  after the quote that opens a command handed to a shell (`bash -c "`, `ssh host "`,
  `powershell "`). Quoted elsewhere, as in `grep "Invoke-WebRequest"`, it does not. An unquoted
  mention (`grep curl notes`) still counts.
- With a folder before it, quoted or not, it counts only where a command begins. Elsewhere it
  is an argument: `git add internal/http`.
- .NET's `Net.WebClient` and `Net.Http.HttpClient` count anywhere.
- Code handed to an interpreter (`-c`, a heredoc, a pipe into `python -`) is read over all its
  lines, and `py`, the launcher on Windows, is an interpreter too.

The first draft let a folder come before the name after any space, which refused plain git
commands, and took no quote but that of `-c`, which lost what 0.1.0 had caught. A review
found both.

**HTTP code in a file** also includes the PowerShell names above, in any letter case, and
`Net.WebClient`.

**Files written from the shell** also include `Set-Content`, `Add-Content`, `Out-File` and
`Tee-Object`. The file is the value of `-Path`, `-LiteralPath` or `-FilePath`, else the
word right after the name, if that is no option. Where none is found, it is taken for a script and
checked. `$null` is no file.

**Reading the address** also includes `$env:EMAIL` and `git config get user.email`.

**Credentials.** `-u` and `--user` count only in lower case and in the same command as a web
command, up to the next `;`, `|`, `&` or newline that is not quoted, in braces or continued.
In 0.1.0 `wget -U`, which sets a User-Agent, and an unrelated `sort -u` made a request pass
unread. PowerShell's `-Credential`, `-Token` and `-UseDefaultCredentials` count in the same
command as one of its own web commands. An `Authorization` key counts anywhere, as before:
scripts set it ahead of the call.

## What stays refused though harmless

A script that holds both HTTP code and the address, or a way to read it, is refused as it is
written, whatever it does with them. Without a parser the two cannot be told apart.

## `/allow-email-once`

It lifts this plugin's refusal only. Where the built-in plugin refuses too, the person runs
the command themselves with `!`. The README and the command's answer say so.

## Tests

- Each rule above is a test that is seen to fail first, with addresses at `example.org`.
- The hook is tested with `PowerShell`, `Monitor` and `NotebookEdit` calls, not only its
  functions.
- A workflow runs `claude plugin test` on Linux, Windows and macOS at each push that touches
  the plugin, with a current Claude Code and 2.1.348, the oldest the other plugins support.
  It needs no sign-in: this was tried with an empty configuration folder.
- Once by hand on Windows: a refused `PowerShell` request to an address that leads nowhere,
  and one let through by the command.

## Documents

The README: the split with the built-in plugin, the tools, what is not seen, the command's
limit. `docs/windows-support.md`: what was found and decided. Version 0.2.0. The marketplace
lists the plugin by its folder, so it is delivered once it is on `main`.
