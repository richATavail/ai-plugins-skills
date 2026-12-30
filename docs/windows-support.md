# Making a plugin work on Windows

What was learned and decided while bringing `ledger-pane` to Windows, with the reasons,
so that the other plugins need not find it out again. It is kept up as the work goes:
add a fact when it has been seen, and a decision when it has been made.

A fact says how it is known. **Tried** means on Windows 11, x64, with Claude Code and Git
installed, and neither Node nor `sqlite3`. **Read** means from documentation or source
only, and may turn out otherwise.

## Facts

| Fact | Known |
|---|---|
| Git for Windows puts `git` on the `PATH`, but not its shell or its `ls`, `grep` and `mkdir` | Tried |
| `HOME` is not set, for a plugin either; `USERPROFILE` is. An SSH session sets it, so a test made over SSH must clear it first | Tried |
| Rust's `home_dir` reads `USERPROFILE` on Windows and, since 1.85, never `HOME` | Read |
| Git writes paths as `C:/work/app`, and a shared folder as `//server/share`. Claude Code gives a plugin `C:\work\app`, for the project (`$.session.root()`) and for the plugin's folder (`$.plugin.root`) | Tried |
| A folder opens in whatever letter case it is typed, and a terminal and Claude Code both keep what was typed: one folder in two cases was two projects | Tried |
| A plugin can start a program in its own folder, by a path with either stroke, with `.exe` or without. The first start took 3.3 s, later ones 60 ms. The program was not signed, but built on that machine | Tried |
| Text that is not English goes through a program's input and output whole | Tried |
| `$.process.run` refuses a command that is found only in the current folder, which keeps a repository from supplying one | Tried |
| Claude has two tools for commands there, `Bash` and `PowerShell` | Tried |
| `python.exe` and `python3.exe` may be there and only lead to the Store | Tried |
| The terminal reports a key's release as well as its press, and a paste as single keys | Tried |
| `claude --plugin-dir <folder>` loads a plugin for one session, with no change to settings. The plugins that are installed run too, so a session made for a trial can write to their data | Tried |
| A plugin can read, write and look at files itself (`$.fs`), and a write makes the folders it needs | Tried |
| `$.fs` also lists, copies, renames and removes. A rename replaces a file already there, where `mv -n` would not, and it sets no permissions. A folder is made only by writing a file into it. A network location is refused by `exists` | Read |
| `$.fs.remove`, `$.fs.rename` and `$.session.machine()` are missing from the types an older Claude Code wrote. `engines["claude-code"]` in `plugin.json` keeps a plugin off on a version outside its range, but only from 2.1.323 on; 2.0.15 to 2.1.75 refuse a plugin that has it | Read |
| GitHub's own runners for a public repository include Windows on x64 and on ARM, free. Both have Rust and Node | Tried |
| An unsigned program in a plugin's zip runs after a real install from a GitHub release: Claude Code's download leaves no mark on it that Windows would ask about. Tried with Smart App Control off | Tried |
| A plugin whose marketplace entry changes from a folder to a zip updates as any other | Tried, on a Mac |
| A Rust program built with `+crt-static` needs only Windows' own libraries | Tried |
| `PowerShell`'s result reaches a hook as `Bash`'s does: `stdout`, `stderr`, `interrupted` | Tried |
| Claude Code may draw without taking the whole terminal, and then takes no mouse: a pane has to be usable by its keys alone. It does so on a Mac too | Tried |
| Claude Code asks whether to trust a new folder before it opens there, and keeps the answer in its settings. `claude -p` does not ask | Tried |
| `$.session.machine()` names the system and the processor: `Windows_NT` and `x86_64`, `Darwin` and `arm64` | Tried |
| A command started with `CREATE_NO_WINDOW` cannot write to the console of what started it, not even through `CON` | Tried |
| A job object ends a command with all it started. Waiting for the job, and not for the command, would also wait for a server the command leaves running | Tried |
| Claude Code refuses to load a plugin that calls `$.env.get` with a name that is not written out there, so a helper is given the values and not the function | Tried |
| `$.process.run` starts a program without a shell, and only a real program: a `.cmd` file needs another way | Read |

## Decisions

Each has its reason and what was turned down, so that another plugin can tell whether it
holds there too.

### Say plainly that Windows is not supported until it is

READMEs name the systems each plugin works on and what fails elsewhere (D-JBK4). A
public plugin that fails without a word costs a stranger an evening.

*For the others:* the same, now.

### Ask people to install nothing

A plugin has to work from its one install. Telling people to install `sqlite3`, Node or a
Unix shell was turned down: each is one more thing to be missing, too old, or not on the
`PATH` that Claude Code sees.

*For the others:* the same. `git` is taken to be there where the plugin is about a
repository, since nothing would work without it.

### Ship a program where the plugin needs what Claude Code cannot do

`ledger-pane` needs SQLite, so it carries its own program, in Rust, which holds SQLite
and needs nothing of the system's (D-X3BE). Node was turned down: Windows machines often
have none.

*For the others:* first see whether `$.fs`, `$.env` and `$.session` do. A plugin that only
runs `git` and handles files should need no program, and then has none to build, sign and
deliver for six kinds of computer.

### Let Claude Code handle files, on every system

`$.fs` takes the place of `ls` and `rm` on a Mac too, not on Windows only, so
that there is one way to write and test. Where a file must not be replaced, `ledger-pane`
uses its program instead, since `$.fs.rename` replaces. Having the program do it was the first draft,
and was dropped once `$.fs` was seen to work on Windows: less of our own to deliver.

*For the others:* the same. `adversarial-review`'s pane reads that way too.

### Move in steps, delivery first

The program first stands in for `sqlite3`, with the plugin's own SQL unchanged, and the
rules move into Rust after (D-E9EK). Delivering a program inside a plugin is the part most
likely to go wrong, so it is tried with the least else changed. Moving everything at once,
and a program on Windows only, were turned down: the first delays Windows, and the second
means testing two ways for good.

*For the others:* change how a thing is reached before what it does.

### One spelling for a path

A path is kept as git writes it, `C:/work/app`, whoever gives it. Two spellings made two
projects of one folder. Letter case makes two as well, and only the system knows a folder's
true name, so `ledger-pane` has its program ask (Rust's `fs::canonicalize`).
*For the others:* the same wherever a path is stored or compared. Without a program, compare
paths on Windows without regard to case.

### Test on GitHub's machines, then by hand on one

The machine at hand has neither Node nor a second processor to try. A workflow runs the
program's and the storage tests on all six kinds of computer at each push, and a person's
machine shows only what a test cannot: Claude Code itself. The one bug that trial found, a
folder in two letter cases, was in how Claude Code names a folder. *For the others:* the
same; the workflow is `.github/workflows/ledger-pane.yml`.

### The home folder is `USERPROFILE` first

On Windows a plugin asks for `USERPROFILE` and then `HOME`. The other way round, a Unix
shell that sets `HOME` to a folder of its own would give the plugin other data than the
person's other programs use. *For the others:* the same wherever they use `HOME`.

### Listen to both of Claude's command tools

A hook on the `Bash` tool alone misses what Claude runs with `PowerShell`. `ledger-pane`
hooks both by a pattern, `/^(?:Bash|PowerShell)$/`, and takes `bd.exe` for `bd`. The
two give their output in one form. *For the others:* the
same. `email-guard` does so from 0.2.0, and reads `Monitor` too, which runs a shell command
on every system.

### Know PowerShell's spellings, not only its tool

Reading the `PowerShell` tool is of little use to a guard that knows Unix commands alone.
`email-guard` 0.2.0 knows `iwr`, `irm` and `curl.exe` in any letter case and with a folder
before them, a command handed on in quotes (`powershell "iwr …"`), files written with
`Set-Content` and its like, `$env:EMAIL`, and `-Credential`.
Some of what this turned up was wrong on a Mac too: `/usr/bin/curl` was not seen, and
`wget -U` was taken for curl's `-u`, a sign-in. *For the others:* wherever a command's text
is matched, try it as PowerShell writes it.

Tried by hand on Windows 11 with Claude Code 2.1.358 and a made-up address: a `PowerShell`
request carrying it was refused, `/allow-email-once` let one through and the next was
refused again, and a request without an address was not stopped.

### Look first at what Claude Code does itself

Claude Code gained a privacy plugin of its own (2.1.317) after `email-guard` was written.
Its source is published, in `mods/privacy` of `anthropics/claude-code`. Comparing the two
showed what ours is still for, and kept us from building the rest again (D-3RX0). *For the
others:* the same before a gap is closed.

### Test on a Mac what a Mac can show

The plugin's own tests stand in for the machine (`session.machine`), the environment and
the paths, so most of what Windows changes is tested anywhere. They do not show how the
real file functions take a path: on a Mac, `D:\t.json` is a file's name. *For the others:*
the same, and then once on Windows.

### Never fill a value into a Windows shell's command

`cmd` and `powershell` read all that follows them as code, and Windows runs a `.cmd` or
`.bat` file through `cmd`, so what an agent or a tracker
supplied is never put after one. *For the others:* the same wherever a command is made
from somebody else's text.

### Keep commands away from the person's terminal

A command that a plugin or its program starts may ask for a password at the terminal
itself, drawing over the screen and taking keys. It is given no terminal, and is ended
with all it started when it takes too long.

*For the others:* this concerns a program of ours that owns a terminal. Claude Code runs
the commands of a plugin.

### A pane works by its keys alone

Where Claude Code takes no mouse, Tab and Enter are all there is. It keeps the focus ring's
place by number, so a button drawn above the ring moves it to another; and a field takes
the ring by itself only while the person has never moved it. `ledger-pane` moves the ring
once the pane is drawn, and onto a field it opens (`$.ui.focus`). *For the others:* try
`/review-pane` with Tab, Enter and typing only.

### A program people start themselves gets a path that stays

A plugin's folder has another path with each version. `ledger-pane` copies its program to
`~/.claude/ledger-pane/bin` when the person asks for it, and keeps that copy up to date. On
Windows a running program can be renamed but not replaced or deleted, so the old one is
moved aside and deleted by a later session. *For the others:* the same, should one bring a
program that people start.

### Set in by four spaces what is to be typed

A command's answer is drawn as markdown, which takes the backslash out of `\.claude`. As
code it stays. *For the others:* look at each path an answer shows, on Windows.

### Start a program in a folder that is sure to be there

A command a plugin runs starts in the shell's folder unless it names another. On any
system that may be a worktree someone just removed, and then nothing starts: the error is
`ENOENT` with the program's name, though it is the folder that is missing. `ledger-pane`
recorded nothing there and `email-guard` could not ask `git` for the address, so it let it
through. The plugins start their programs in `$.plugin.root` now, and give every path whole
(D-VAN8). *For the others:* the same, and a relative path from Claude is made whole first.

### Say what a build holds

A program is made of other people's libraries, most of which ask that their license goes
with each copy. `ledger-pane/licenses.py` lists them for the zip. *For the others:* only
if a plugin gains a program.

### Lock a file of its own, opened to read and write

On Windows a file opened only to append cannot be locked, and one that is locked cannot be
read by others. `adversarial-review` locks an empty `lock` in a run's folder and leaves the
files that hold something alone. This compiled for Windows and passed on a Mac; only a
test there showed it. *For the others:* the same, where several agents write at once.

### Try again to replace a file that is open

Windows refuses to replace a file while another program has it open without leave to delete
it, as a virus scanner may for a moment. `adversarial-review` tries for a second, and
records that a review is over only once its report is there. *For the others:* the same for
any file that is written beside the old one and takes its place.

### Start no editor through a script, and none a project names freely

A `.cmd` file is read by Windows' shell, which may run part of a file's name. The program
beside it is started instead. And a project's own settings, which may be a stranger's,
choose only among known editors. *For the others:* the same for any program started with a
name that an agent wrote.

### Quote for PowerShell and a Unix shell at once

Both leave text between single quotes alone, but each writes a quote within them its own
way, and PowerShell ends them at curly ones too. Where a command must serve both, those
characters are kept out of it. *For the others:* give Claude a tool in place of a command
where that can be done.

### Hand something over by making a file that must not be there yet

`adversarial-review`'s terminal view leaves a review for a chat as a file, and one alone may
have it, the chat or the view that takes it back. Whoever makes a second file beside it, with
`create_new`, has it. The first draft gave the file another name instead, as only one of
several can do on macOS and Linux. On Windows several can: a rename there is done to the
opened file, not to its name, so whoever opened it in time renames it again. GitHub's
Windows computers showed it. *For the others:* never take a rename that succeeded for proof
of being the only one.

### Start `claude.exe` alone, and give the clipboard UTF-16

From the terminal view Claude Code is started with what was picked. Where Windows has only
a `claude.cmd`, copying the command is offered instead: a shell would read the names in it.
`clip.exe` takes text of any language only as UTF-16, and without the mark that UTF-16 may
begin with: the mark is copied too, unseen, and a command pasted with it no longer begins
with its slash. Three characters (U+0A00, U+0A0D and the Malayalam letter U+0D0A) have it copy
nearly nothing, so with those the terminal is asked instead.
*For the others:* the same.

### Read a settings file however Windows wrote it

`view --looks > view.toml` in Windows' own PowerShell writes UTF-16, and some programs there
put a mark before UTF-8. The terminal view of `adversarial-review` reads all three; at first
it refused the file that its README had said how to make. `ledger-pane`'s does so from 3.1.1.
*For the others:* the same for any file that a person may make with `>`.

### Build and test for Windows from a Mac

`cargo xwin` (with Microsoft's SDK, under its license) builds the program and its tests on a
Mac, and they are copied to a Windows computer to run. The tests of `adversarial-review` are
told by `REVIEW_REPOSITORY` and `REVIEW_PROGRAM` where their files are there. *For the
others:* a faster way than GitHub to try a change, and no substitute for it before a
release.

### Run the tests on the PC before a push

foreman's own tests run on a Windows 11 PC as a job of foreman's (2026-12-30), from the `foreman` folder:
`foreman run --on windows --try -- "C:/Program Files/Git/bin/sh.exe" -c 'cargo test --locked --no-fail-fast'`. Git's `bin/sh.exe` is
named whole, since git's installer puts only `git` on the `PATH`, and it brings the other Unix programs that some
tests use, as GitHub's machines have them. On 4 cores the first build takes 4 to 6 minutes, and the tests 5. They found on the first day what
GitHub's machines had not shown: the next entry. *For the others:* the same command, from their folder.

### Give a slow computer time before calling something stuck

A look at all processes took up to 2.6 seconds on that PC while it built, and twice over 10. foreman's guard, which ends a
job whose runner has stopped, took 8 seconds without a sign for that. It ended two healthy jobs, one process after
another, and they were told as failed with exit code 1, with no word of why. That is so in all versions up to 0.10.0. The sign of life now comes from a thread of its own, for as long as the
runner is at one thing for less than a minute, and a job that the guard ended is called cut off. *For the others:* a
sign of life that hangs on the work itself says how fast the computer is, not whether the program lives.

### What git's shell takes for unwritable

The `sh` of Git for Windows takes a file that was opened only to be appended to for one that cannot be written, and what it
prints is lost without an error. foreman opened its logs so until 0.9.0; since 0.10.0 it opens them to write, and all
that writes shares the one open file (2026-12-29). *For the others:* the same for whatever a shell is to print into.

### Shared cases where two programs follow one rule

While a rule is in two languages, both run the same cases (`contract/ledger-pane`).
*For the others:* only if a plugin gains a program.

## What each plugin uses that Windows lacks

| Plugin | Uses | First thought |
|---|---|---|
| `ledger-pane` | `sqlite3`, `mkdir`, `ls`, `mv`, `rm`, `cmp`, `chmod`, `grep`, `HOME`, paths that begin with `/` | A program for SQLite, `$.fs` for most of the rest |
| `adversarial-review` | Until 0.7.1: `which`, `rm`, `HOME`, paths that begin with `/`, and `python3` scripts and Unix shell steps in its skills | A program and tools for Claude (0.8.0). `$.fs` for what the pane reads |
| `foreman` | Nothing that is known: a program from the start | Its view and a live session are still to be tried on the Windows PC |
| `email-guard` | Only `git`. But until 0.2.0 it read the commands of the `Bash` tool alone | Commands Claude ran with the `PowerShell` tool passed it unread, which for a guard is worse than failing |

### Ask for the oldest Claude Code that works, not the newest

`ledger-pane` 3.0.0 asked in `engines` for the version it was made with. Zed's Claude agent
brings a Claude Code of its own, two versions behind, so the plugin was off there without a
word in the chat. *For the others:* run the plugin's tests with older versions, name the
oldest that passes, and see that it is not above the one Zed brings.

### Ending all that a program started

`foreman` ends a build with everything it started. On macOS and Linux it follows sessions, parents and a mark in the
surroundings. On Windows a job object does all of that: it is made to end what is in it once nobody holds it, so a build goes
even when the program that started it is killed. That is why only macOS and Linux have the gate and need the guard.
Nothing can be asked politely to end there, so a build is ended at once. *For the others:* use a job object with that
flag for whatever may outlive its starter. So it is written, and checked by the compiler for Windows; it has not run there yet.

A line of `--each` is run by `cmd` there and by `sh` elsewhere, and is passed on as it is, since `cmd` does not read
quotation marks as other programs do.

### What outlives its starter must not inherit the starter's handles

A program started from Rust on Windows gets every handle that can be inherited, also when its own input and output are
set to nothing. Among them is the pipe that Claude Code reads the starter's output from. The starter ends, the pipe stays
open, and Claude Code's command returns only when the *started* program is over. `foreman run --then` was so waited for
until its build ended.

foreman therefore starts it by PowerShell's `Start-Process`, which passes no handles on, and gives it the words in
environment variables, so that nothing has to be quoted. It passes on GitHub's Windows, on Intel and ARM. Not tried:
whether such a program outlives Claude Code itself there. *For the others:* the same, for whatever is to go on by itself.

Tried over SSH on Windows 11 (2026-12-28): it also outlives a connection that is cut, with all it started, and can be
stopped from the next one. **That holds only where the command that SSH ran is over by then** (2026-12-29). If it still runs when the
connection is cut, Windows' SSH server ends it with all that was ever started from it, `Start-Process` or not. What is to go on has to be started by
Windows itself: PowerShell's `Invoke-CimMethod -ClassName Win32_Process -MethodName Create`. It passes no handles on
either, and the program gets the variables that the person has when they sign in, not those of the starter.

It costs about a third of a second. On a Windows 11 machine with 4 cores (2026-12-28, 14 runs each, medians) a command
that does nothing took 1.4 s through `foreman run` and 1.75 s when handed over, and PowerShell doing nothing 0.54 s.
On a Mac the first two are 0.10 and 0.15 s.

Since 0.6.0 every job is started so, and `foreman run` only watches it. A run called git 18 times, each a program that
Windows takes its time to start; it does so 15 times now. PowerShell's own `PSModulePath` is taken out again, so that a job
gets the variables that its starter had. *Not yet tried on Windows:* that, how long a run takes now, and that a job ends
with a `foreman run` that is ended.

### A path that begins with `/` is not a whole one

`/some/folder` has no drive on Windows, so Rust's `Path::is_absolute` says no. `adversarial-review`
(0.17.0) refused it rightly in its settings, but said that a path "must begin with /", which it did.
*For the others:* say "a whole path", and have tests make one from a temporary folder rather than
write it out. The cross-check from a Mac does not see this, since it runs nothing.

### Say which line ends git writes

`core.autocrlf=false` alone does not keep files as they are sent. Where a project says `* text=auto`, git on Windows still
writes `\r\n`, and calls the folder unchanged. foreman sets `core.eol=lf` too in the folders it fills on another computer.
*For the others:* set both wherever files have to be the same to the byte.

## Not possible

- **A project on a shared folder** (`\\server\share`). Claude Code lets no plugin read
  files there, by its API's description. A pane that reads the project's files should say
  so instead of showing nothing, as `adversarial-review`'s does. Its tools for Claude go
  through the program, which reads them.

## Not known yet

- Whether a program that is killed in the moment it starts another leaves that behind,
  frozen. foreman's test of it failed once in ten runs on GitHub's Windows with an ARM
  processor (2026-12-27). The gap is there: by the source of `process-wrap` 9.1.1 the new
  process is made frozen, tied to a job object, and only then let go, so whoever dies
  between the first two leaves it. That this is what the test met is likely, but was not
  seen. It would do nothing, and stay until somebody ends it. The test now says whether what is left ever ran.

- Anything live on a Windows machine with an ARM processor. The program and the storage
  tests pass on GitHub's.
- How the terminal view of `adversarial-review` (0.9.0) looks in Windows Terminal, and
  whether it opens an editor there. Everything else was tried on Windows 11 over SSH: the
  keys, also while the window changes its size, the mouse, pasting, deciding, handing over to
  a chat, copying the command, and starting Claude Code and coming back.
- Whether a console window flashes when a plugin runs a program: a trial over SSH shows no
  windows.
