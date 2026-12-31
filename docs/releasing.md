# How a release is made here

For a session that is told to build and release a version. Each plugin has its own version: `foreman`, `ledger-pane` and
`adversarial-review`. foreman contains the other two, so where their code changed they are released before it.

## Before

1. Everything that belongs to it is committed, and an independent review of all since the last release has no finding open.
2. The version is raised in `<name>/Cargo.toml`, in its `Cargo.lock` and in `plugins/claude-code/<name>/.claude-plugin/plugin.json`; for ledger-pane and
   adversarial-review in the `Cargo.lock` of foreman and of `plugin-tests` too.
3. `<name>/RELEASE.md` says what is new, for somebody who uses it. The READMEs, the setup prompt and the pictures of the tour are up to date:
   `bash foreman/demo.sh --pictures docs/tour`, and the same with `itself` at the end.
4. The tests, lints and formats of all four crates pass, and so do `claude plugin test .` and `claude plugin validate .` in each plugin.
5. The change holds nothing private: no names of people, computers or other projects.

## The release

1. Push the branch `foreman` together with a tag `<name>-<version>` for each plugin. GitHub builds and tests on six systems, and
   makes a draft of each release.
2. Once all of them passed, load each draft down, compare it with its `SHA256SUMS.txt`, and see that the program says its new version.
3. Publish the drafts: ledger-pane, adversarial-review, then foreman.
4. Enter the new addresses and sums in `.claude-plugin/marketplace.json`, as a commit of its own. Try an installation from it with an empty
   `CLAUDE_CONFIG_DIR`, and only then push `main`.
5. Update the plugins here, close the tickets, and mark the rows of the plan.

The tag of a published version is never moved: what is wrong with it is mended in the next one. Where the tests on GitHub
failed and neither a release nor a draft was made, the tag is set to the mended commit and pushed again.
