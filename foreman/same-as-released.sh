#!/usr/bin/env bash
# Fails where the ledger's or the reviews' code differs from its own latest
# release. Both are a part of foreman, which is not to have what their plugins
# do not have yet: two versions of one tool would meet at one record.
#
# Only what is built into a program counts, and not its tests.
set -euo pipefail
cd "$(dirname "$0")/.."
is_same=true
for tool in ledger-pane adversarial-review; do
	tag="$(git tag --list "$tool-*" --sort=-version:refname | head -n 1)"
	if [ -z "$tag" ]; then
		echo "There is no release of $tool here. Fetch the tags." >&2
		exit 1
	fi
	if git diff --quiet "$tag" -- "$tool/src" "$tool/Cargo.toml" tool-screen/src tool-screen/Cargo.toml; then
		echo "$tool is as in $tag."
	else
		echo "$tool is not as in $tag:" >&2
		git diff --stat "$tag" -- "$tool/src" "$tool/Cargo.toml" tool-screen/src tool-screen/Cargo.toml >&2
		is_same=false
	fi
done
$is_same
