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
