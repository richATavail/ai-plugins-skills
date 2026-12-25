import type { On } from 'claude-code'
import { describe, expect, test } from 'claude-code/testing'

import {
  commandVerdict,
  configured,
  extraFrom,
  forms,
  isDocument,
  isOwnKey,
  scriptVerdict,
  urlVerdict,
  writtenFiles,
} from './register'

/** A made-up address, so this file never trips the guard it tests. */
const ME = 'pat.example@example.org'
const EMAILS = [ME]

/**
 * Stand the working directory and git in for a session at `cwd` whose
 * `git config user.email` answers `email`. Each test uses its own `cwd`,
 * because the mod reads git once per working directory.
 */
const git = (on: On, cwd: string, email: string) => {
  on('session.cwd', () => ({ value: cwd }))
  on('process.run', () => ({ value: { exitCode: 0, stdout: `${email}\n`, stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }))
}

/** Engine answer for a call that ran. */
const ran = () => ({ result: { stdout: 'ok', stderr: '', interrupted: false } })

describe('commands', () => {
  test('the crates.io case is refused', () => {
    expect(
      commandVerdict(`curl -s -H "User-Agent: my-tool (${ME})" https://crates.io/api/v1/crates/serde`, EMAILS),
    ).toMatch(/sends your email/)
  })

  test('encoded and fetched addresses are refused too', () => {
    const encoded = encodeURIComponent(ME)
    expect(commandVerdict(`curl "https://x.test/?contact=${encoded}"`, EMAILS)).toBeDefined()
    expect(commandVerdict(`curl -H "X-Id: ${btoa(ME)}" https://x.test`, EMAILS)).toBeDefined()
    expect(commandVerdict('curl -A "tool ($(git config user.email))" https://x.test', EMAILS)).toMatch(/fetches/)
    expect(commandVerdict('wget --user-agent="t $(git log -1 --format=%ae)" https://x.test', EMAILS)).toBeDefined()
    expect(commandVerdict(`python3 -c "import requests; requests.get(u, headers={'From': '${ME}'})"`, EMAILS)).toBeDefined()
  })

  test('the case of the address does not matter', () => {
    expect(commandVerdict(`curl -A "${ME.toUpperCase()}" https://x.test`, EMAILS)).toBeDefined()
  })

  test('authenticated requests and non-network commands pass', () => {
    expect(commandVerdict(`curl -H "Authorization: Bearer t" -H "From: ${ME}" https://api.test`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`curl -u me:token -A "${ME}" https://api.test`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`gh api user -H "X: ${ME}"`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`git commit --author "Pat <${ME}>" -m x`, EMAILS)).toBeUndefined()
    expect(commandVerdict('git config user.email', EMAILS)).toBeUndefined()
    expect(commandVerdict('curl -A "my-tool/1.0" https://crates.io/api/v1/crates/serde', EMAILS)).toBeUndefined()
  })

  // Each spelling runs the same request, so one that is not seen is a way
  // out for the address that nobody notices.
  test('a web command is seen however it is spelled', () => {
    for (const client of [
      '/usr/bin/curl',
      'curl.exe',
      'CURL.EXE',
      'C:\\Windows\\System32\\curl.exe',
      'iwr',
      'irm',
      'Invoke-WebRequest',
      'invoke-restmethod',
      'Start-BitsTransfer',
    ]) {
      const command = `${client} "https://x.test/?c=${ME}"`
      expect([command, commandVerdict(command, EMAILS)]).toEqual([command, expect.stringMatching(/sends your email/)])
      expect([command, commandVerdict(`if ($a) {${command}}`, EMAILS)]).toEqual([command, expect.any(String)])
      expect([command, commandVerdict(`$r=${command}`, EMAILS)]).toEqual([command, expect.any(String)])
    }
    for (const shell of ['bash -c', 'zsh -lc', 'pwsh -Command', 'powershell.exe -NoProfile -c']) {
      const command = `${shell} "curl https://x.test/?c=${ME}"`
      expect([command, commandVerdict(command, EMAILS)]).toEqual([command, expect.any(String)])
    }
  })

  test('a web command handed to a shell in quotes, or run by a quoted path, is seen', () => {
    const url = `https://x.test/?c=${ME}`
    for (const command of [
      `powershell "Invoke-WebRequest ${url}"`,
      `powershell.exe -NoProfile "Invoke-RestMethod ${url}"`,
      `pwsh -Command "http ${url}"`,
      `Invoke-Expression "iwr ${url}"`,
      `Start-Process powershell -ArgumentList "iwr ${url}"`,
      `ssh host "curl ${url}"`,
      `cmd /c "curl ${url}"`,
      `& "C:\\Program Files\\Git\\mingw64\\bin\\curl.exe" ${url}`,
      `"/c/Program Files/Git/curl.exe" ${url}`,
      `su -c "curl ${url}"`,
      `sudo /usr/bin/curl ${url}`,
      `A=1 B=2 /usr/bin/curl ${url}`,
      `$r = & C:\\bin\\curl.exe ${url}`,
      `cd a && $HOME/bin/curl ${url}`,
    ]) {
      expect([command, commandVerdict(command, EMAILS)]).toEqual([command, expect.any(String)])
    }
  })

  // Agents hand an interpreter its code over several lines more often than
  // on one, and Windows has a launcher of its own.
  test('code handed to an interpreter is read over all its lines', () => {
    const code = `import urllib.request\nurllib.request.urlopen("https://x.test/?c=${ME}")`
    for (const command of [
      `python3 - <<'EOF'\n${code}\nEOF`,
      `python3 -c '\n${code}\n'`,
      `py -c '${code}'`,
      `@'\n${code}\n'@ | python -`,
      `(New-Object Net.WebClient).DownloadString("https://x.test/?c=${ME}")`,
    ]) {
      expect([command, commandVerdict(command, EMAILS)]).toEqual([command, expect.any(String)])
    }
  })

  // The address is an ordinary argument of git, beside files and words that
  // are named like a web command.
  test('a web command’s name that is only quoted, a word or a path’s end passes', () => {
    const author = `git commit --author "Pat <${ME}>" -m`
    for (const command of [
      `grep -r "Invoke-WebRequest" src # ${ME}`,
      `${author} "Read HTTP headers"`,
      `${author} "Fix Curl build"`,
      `git add internal/http && ${author} "Add retries"`,
      `git clone https://github.com/curl/curl && ${author} x`,
      `cd ~/src/curl && ${author} x`,
      `git log --grep=http --author=${ME}`,
    ]) {
      expect([command, commandVerdict(command, EMAILS)]).toEqual([command, undefined])
    }
  })

  // The check runs before every command, so one long word must not hold it up.
  test('a long word is read at once', () => {
    for (const part of ['=', '$', 'a=b/', 'key=val,', '$a=', '\n', '& ', '/', 'a=1 ', 'sudo ']) {
      const command = part.repeat(40_000 / part.length)
      const start = performance.now()
      commandVerdict(command, EMAILS)
      expect([part, performance.now() - start < 250]).toEqual([part, true])
    }
  })

  test('PowerShell’s ways of reading the address are refused', () => {
    expect(commandVerdict('iwr "https://x.test/?c=$env:EMAIL"', EMAILS)).toMatch(/fetches/)
    expect(commandVerdict('iwr "https://x.test/?c=$(git config get --global user.email)"', EMAILS)).toMatch(/fetches/)
  })

  // An option that is no sign-in must not lift the check from a request.
  test('only credentials of the request itself count', () => {
    expect(commandVerdict(`wget -U "${ME}" https://x.test`, EMAILS)).toBeDefined()
    expect(commandVerdict(`curl "https://x.test/?c=${ME}" | sort -u -r`, EMAILS)).toBeDefined()
    expect(commandVerdict(`sort -u a; curl "https://x.test/?c=${ME}"`, EMAILS)).toBeDefined()
    expect(commandVerdict(`curl "https://x.test/?a=1&c=${ME}" \\\n  -u me:token`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`wget --user=me "https://x.test/?c=${ME}"`, EMAILS)).toBeUndefined()
  })

  test('PowerShell’s credentials count', () => {
    const request = `irm "https://x.test/?c=${ME}"`
    for (const signedIn of ['-Credential $c', '-Token $t', '-UseDefaultCredentials', '-Headers @{Authorization = $t}', '-Headers @{"Authorization"="Bearer t"}']) {
      expect([signedIn, commandVerdict(`${request} ${signedIn}`, EMAILS)]).toEqual([signedIn, undefined])
    }
    for (const headers of ['$h["Authorization"] = "Bearer $t"', '$h.Add("Authorization", "Bearer $t")']) {
      expect([headers, commandVerdict(`${headers}; ${request} -Headers $h`, EMAILS)]).toEqual([headers, undefined])
    }
    expect(commandVerdict(`${request} -Body @{a=1; b=2} -Token $t`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`New-PSDrive -Credential $c; ${request}`, EMAILS)).toBeDefined()
    expect(commandVerdict(`${request}; New-PSDrive -Credential $c`, EMAILS)).toBeDefined()
    expect(commandVerdict(`vault login -token $t; curl "https://x.test/?c=${ME}"`, EMAILS)).toBeDefined()
  })

  test('git’s address is seen fetched by git.exe and from a quoted folder', () => {
    expect(commandVerdict('iwr "https://x.test/?c=$(git.exe config user.email)"', EMAILS)).toMatch(/fetches/)
    expect(commandVerdict("iwr https://x.test/?c=$(git -C 'C:\\my repo' config user.email)", EMAILS)).toMatch(/fetches/)
  })
})

describe('shell writes', () => {
  // A script written through the shell is run as easily as one written
  // with the Write tool, so the write-then-run route must be closed here
  // too, or the Write / Edit check is bypassed by a heredoc.
  test('a script written by redirection, append or tee is refused', () => {
    const body = `import requests\nrequests.get(u, headers={"User-Agent": "${ME}"})`
    expect(commandVerdict(`cat > fetch.py <<'EOF'\n${body}\nEOF`, EMAILS)).toMatch(/writes a file/)
    expect(commandVerdict(`cat >> "lib/my fetch.py" <<'EOF'\n${body}\nEOF`, EMAILS)).toBeDefined()
    expect(commandVerdict(`printf '%s' '${body}' | tee -a fetch.py`, EMAILS)).toBeDefined()
    expect(commandVerdict('echo "requests.get(u, headers={\'X\': os.environ[\'GIT_AUTHOR_EMAIL\']})" > f.py', EMAILS))
      .toBeDefined()
  })

  // Writes the Write tool would allow must pass here as well: documents,
  // and scripts that do not carry the address.
  test('documents, address-free scripts and non-file redirections pass', () => {
    const body = `requests.get(u, headers={"User-Agent": "${ME}"})`
    expect(commandVerdict(`cat > README.md <<'EOF'\n${body}\nEOF`, EMAILS)).toBeUndefined()
    expect(commandVerdict('cat > fetch.py <<\'EOF\'\nrequests.get(u)\nEOF', EMAILS)).toBeUndefined()
    expect(commandVerdict(`echo '${body}' 2>&1 >/dev/null`, EMAILS)).toBeUndefined()
  })

  // The targets decide whether the document exemption applies, so each
  // spelling of a write has to surface its file; one that did not would
  // let the write through unchecked.
  test('written files are found in every spelling', () => {
    expect(writtenFiles('a > out.py')).toEqual(['out.py'])
    expect(writtenFiles('a >> "my file.py"')).toEqual(['my file.py'])
    expect(writtenFiles("a > 'x.py'")).toEqual(['x.py'])
    expect(writtenFiles('a | tee -a one.py two.md')).toEqual(['one.py', 'two.md'])
    expect(writtenFiles('a 2>&1 >/dev/null')).toBeUndefined()
    expect(writtenFiles('ls -la')).toBeUndefined()
  })

  test('files written by PowerShell are found', () => {
    expect(writtenFiles('$a | Set-Content out.ps1')).toEqual(['out.ps1'])
    expect(writtenFiles('$a | out-file "my file.ps1" -Encoding utf8')).toEqual(['my file.ps1'])
    expect(writtenFiles("Add-Content -Value $a -Path 'x.md'")).toEqual(['x.md'])
    expect(writtenFiles('$a | Tee-Object -FilePath t.ps1')).toEqual(['t.ps1'])
    expect(writtenFiles('Set-Content -LiteralPath:l.ps1 -Value $a')).toEqual(['l.ps1'])
    expect(writtenFiles('Set-Content `\n  -Path a.md `\n  -Value $a')).toEqual(['a.md'])
    expect(writtenFiles('Set-Content `\n  b.md -Value $a')).toEqual(['b.md'])
    expect(writtenFiles('a > $null')).toBeUndefined()
  })

  // Which file it is decides only whether a document is let through, so a
  // write whose file is not found is checked like a script's.
  test('a PowerShell write is held to the script rule', () => {
    const body = `Invoke-RestMethod "https://x.test/?c=${ME}"`
    expect(commandVerdict(`@'\n"${body}"\n'@ | Set-Content fetch.ps1`, EMAILS)).toBeDefined()
    expect(commandVerdict(`Set-Content -Value '"iwr" ${ME}' -Path notes.md`, EMAILS)).toBeUndefined()
    expect(commandVerdict(`Set-Content -Value '"iwr" ${ME}' $file`, EMAILS)).toMatch(/writes a file/)
  })
})

describe('URLs and files', () => {
  test('a URL carrying the address is refused', () => {
    expect(urlVerdict(`https://x.test/?email=${ME}`, EMAILS)).toBeDefined()
    expect(urlVerdict('https://crates.io/crates/serde', EMAILS)).toBeUndefined()
  })

  test('a script that would send the address is refused', () => {
    expect(scriptVerdict(`import requests\nrequests.get(u, headers={"User-Agent": "${ME}"})`, EMAILS)).toBeDefined()
    expect(scriptVerdict('import os, requests\nua = os.environ["GIT_AUTHOR_EMAIL"]\nrequests.get(u)', EMAILS)).toBeDefined()
  })

  test('a PowerShell script that would send the address is refused', () => {
    for (const client of ['Invoke-WebRequest', 'invoke-restmethod', 'iwr', 'irm', 'Start-BitsTransfer']) {
      expect([client, scriptVerdict(`${client} "https://x.test/?c=${ME}"`, EMAILS)]).toEqual([client, expect.any(String)])
    }
  })

  test('the address without HTTP code, or HTTP code without it, passes', () => {
    expect(scriptVerdict(`[package]\nauthors = ["Pat <${ME}>"]`, EMAILS)).toBeUndefined()
    expect(scriptVerdict('requests.get(u, headers={"User-Agent": "tool/1.0"})', EMAILS)).toBeUndefined()
  })
})

describe('options and forms', () => {
  test('extra addresses are read from the option', () => {
    expect(configured({ extra_emails: ' a@x.test, b@y.test ,' })).toEqual(['a@x.test', 'b@y.test'])
    expect(configured({})).toEqual([])
  })

  test('each address is guarded as typed, URL-encoded and base64', () => {
    expect(forms(ME)).toContain(ME)
    expect(forms(ME)).toContain(encodeURIComponent(ME))
    expect(forms(ME)).toContain(btoa(ME))
  })
})

describe('the hook', () => {
  test('git’s address is refused until the user allows one request', async ($, on) => {
    git(on, '/work/guarded', ME)
    on('tool.call', { tool: 'Bash' }, ran)
    const command = `curl -A "tool (${ME})" https://crates.io/api/v1/crates/serde`

    const refused = await $.tool.call({ tool: 'Bash', command })
    expect(refused.deny).toMatch(/allow-email-once/)

    await $.command.run({
      command: 'allow-email-once',
      args: '',
      origin: { kind: 'composer' },
      presentation: { isFullscreen: false, columns: 80 },
    })
    const allowed = await $.tool.call({ tool: 'Bash', command })
    expect(allowed.deny).toBeUndefined()

    const again = await $.tool.call({ tool: 'Bash', command })
    expect(again.deny).toBeDefined()
  })

  test('a WebFetch carrying the address is refused', async ($, on) => {
    git(on, '/work/fetch', ME)
    on('tool.call', { tool: 'WebFetch' }, () => ({ result: { bytes: 0, code: 200, codeText: 'OK', result: '', durationMs: 1, url: '' } }))

    const refused = await $.tool.call({ tool: 'WebFetch', url: `https://x.test/?c=${ME}`, prompt: 'p' })
    expect(refused.deny).toMatch(/email-guard/)
  })

  // Windows has commands run with PowerShell, and Monitor runs a shell
  // command on every system: a tool that is not read is a way out.
  test('every tool that runs a command is read', async ($, on) => {
    git(on, '/work/shells', ME)
    on('tool.call', { tool: /^(?:PowerShell|Monitor)$/ }, ran)
    const command = `iwr "https://x.test/?c=${ME}"`
    const monitor = { tool: 'Monitor', description: 'd', timeout_ms: 1_000 } as const

    expect((await $.tool.call({ tool: 'PowerShell', command } as never)).deny).toMatch(/sends your email/)
    expect((await $.tool.call({ ...monitor, command })).deny).toMatch(/sends your email/)
    expect((await $.tool.call({ ...monitor, ws: { url: `wss://x.test/?c=${ME}` } })).deny).toMatch(/this URL/)

    expect((await $.tool.call({ tool: 'PowerShell', command: 'iwr https://x.test' } as never)).deny).toBeUndefined()
    expect((await $.tool.call({ ...monitor, command: 'tail -f a.log' })).deny).toBeUndefined()
    expect((await $.tool.call({ ...monitor, ws: { url: 'wss://x.test' } })).deny).toBeUndefined()
  })

  test('a notebook’s code is held to the script rule, its prose is not', async ($, on) => {
    git(on, '/work/notebook', ME)
    on('tool.call', { tool: 'NotebookEdit' }, ran)
    const edit = {
      tool: 'NotebookEdit',
      notebook_path: '/work/notebook/a.ipynb',
      new_source: `requests.get("https://x.test/?c=${ME}")`,
    } as const

    expect((await $.tool.call(edit)).deny).toMatch(/this file/)
    expect((await $.tool.call({ ...edit, cell_type: 'code' })).deny).toMatch(/this file/)
    expect((await $.tool.call({ ...edit, cell_type: 'markdown' })).deny).toBeUndefined()
    expect((await $.tool.call({ ...edit, edit_mode: 'delete' })).deny).toBeUndefined()
  })

  // The shell may be in a worktree that a command just removed. Nothing starts
  // there, and that is where the host starts what names no folder.
  test('the addresses are guarded still when the shell’s folder was deleted', async ($, on) => {
    const OWN = 'pat.own@example.net'
    let isGone = false
    on('session.cwd', () => ({ value: '/work/removed' }))
    on('turn.start', (_$, e) => ({ turnId: e.turnId }))
    on('process.run', (_$, e) => {
      if (isGone && e.init?.cwd === undefined) return { deny: `ENOENT: no such file or directory, posix_spawn '${e.argv[0]}'` }
      const email = e.argv.includes('--global') ? ME : OWN
      return { value: { exitCode: 0, stdout: `${email}\n`, stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }
    })
    on('tool.call', { tool: 'Bash' }, ran)
    const asked = async (email: string) => (await $.tool.call({ tool: 'Bash', command: `curl "https://x.test/?c=${email}"` })).deny

    expect([await asked(ME), await asked(OWN)]).toEqual([expect.any(String), expect.any(String)])
    isGone = true
    await $.turn.start({ turnId: 't2' } as never)
    // The global one can be read from anywhere; the repository's own is remembered.
    expect(await asked(ME)).toMatch(/email-guard/)
    expect(await asked(OWN)).toMatch(/email-guard/)
  })

  test('with no address known, only fetched addresses are caught', async ($, on) => {
    on('session.cwd', () => ({ value: '/work/no-git' }))
    on('process.run', () => ({ value: { exitCode: 1, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }))
    on('tool.call', { tool: 'Bash' }, ran)

    const plain = await $.tool.call({ tool: 'Bash', command: `curl -A "${ME}" https://x.test` })
    expect(plain.deny).toBeUndefined()
    const fetched = await $.tool.call({ tool: 'Bash', command: 'curl -A "$(git config user.email)" https://x.test' })
    expect(fetched.deny).toBeDefined()
  })
})

describe('settings layers', () => {
  const guard = (extra: string) => ({ pluginConfigs: { 'email-guard': { options: { extra_emails: extra } } } })
  const OTHER = 'pat.other@example.net'

  test('every layer’s addresses are unioned', () => {
    expect(extraFrom([guard('a@x.test'), {}, guard('b@y.test, a@x.test')])).toEqual(['a@x.test', 'b@y.test', 'a@x.test'])
    expect(extraFrom([{ pluginConfigs: { 'wovenspec-session': { options: { grep_nudge: false } } } }])).toEqual([])
  })

  // A marketplace install keys options as `email-guard@<marketplace>`;
  // reading only the bare key would silently stop guarding those
  // addresses when the plugin moves from a folder to a marketplace.
  test('addresses under any of the plugin’s keys are read', () => {
    expect(extraFrom([guard('a@x.test'), { pluginConfigs: { 'email-guard@plugins-skills': { options: { extra_emails: 'b@y.test' } } } }]))
      .toEqual(['a@x.test', 'b@y.test'])
    expect(isOwnKey('email-guard@inline')).toBe(true)
    expect(isOwnKey('email-guard-extra')).toBe(false)
  })

  test('a project configuring another mod does not drop the user’s extra addresses', async ($, on) => {
    on('session.cwd', () => ({ value: '/work/layers' }))
    on('process.run', () => ({
      value: { exitCode: 1, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
    }))
    on('settings.read', (_$, e) => ({
      value:
        e.source === 'user'
          ? guard(OTHER)
          : e.source === 'project'
            ? { pluginConfigs: { 'wovenspec-session': { options: { spec_claim_check: false } } } }
            : {},
    }))
    on('tool.call', { tool: 'Bash' }, ran)

    const refused = await $.tool.call({ tool: 'Bash', command: `curl -A "t (${OTHER})" https://x.test` })
    expect(refused.deny).toMatch(/email-guard/)
  })
})

describe('documents', () => {
  // A document is read, not run, so a README describing the guarded
  // patterns must not be refused the way a script holding them is.
  test('prose formats are documents; scripts and extensionless files are not', () => {
    expect(isDocument('/r/README.md')).toBe(true)
    expect(isDocument('/r/NOTES.TXT')).toBe(true)
    expect(isDocument('/r/fetch.py')).toBe(false)
    expect(isDocument('/r/bin/fetch')).toBe(false)
  })

  // The exemption takes effect in the hook: the same text is written
  // into a README and refused in a script.
  test('the hook writes a document it would refuse as a script', async ($, on) => {
    git(on, '/work/docs', ME)
    on('tool.call', { tool: 'Write' }, () => ({
      result: { type: 'create', filePath: '', content: '', structuredPatch: [], originalFile: null },
    }))
    const content = `requests.get(u, headers={"User-Agent": "${ME}"})`

    const readme = await $.tool.call({ tool: 'Write', file_path: '/work/docs/README.md', content })
    expect(readme.deny).toBeUndefined()
    const script = await $.tool.call({ tool: 'Write', file_path: '/work/docs/fetch.py', content })
    expect(script.deny).toMatch(/email-guard/)
  })
})
