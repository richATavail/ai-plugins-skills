#!/usr/bin/env bash
# Makes what a release has beside the plugin's zip: its text, and the checksum.
#
#   notes.sh <plugin's zip> <folder>
#
# The folder is made, and gets notes.md, which is RELEASE.md with the zip's
# version filled in, and SHA256SUMS.txt.
set -euo pipefail
plugin="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
if [ -e "$2" ]; then
	echo "There is a $2 already." >&2
	exit 1
fi
told() {
	unzip -p "$plugin" .claude-plugin/plugin.json |
		python3 -c "import json, sys; print($1)"
}
version="$(told 'json.load(sys.stdin)["version"]')"
needs="$(told 'json.load(sys.stdin)["engines"]["claude-code"].removeprefix(">=")')"
text="$(dirname "$0")/RELEASE.md"
if ! grep -qxF "**New in $version**" "$text"; then
	echo "RELEASE.md does not say what is new in $version." >&2
	exit 1
fi
mkdir -p "$2"
sed -e "s/@VERSION@/$version/g" -e "s/@NEEDS@/$needs/g" "$text" >"$2/notes.md"
if grep -n '@[A-Z]*@' "$2/notes.md"; then
	echo "RELEASE.md has a mark that nothing fills in." >&2
	exit 1
fi
sums() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
(cd "$(dirname "$plugin")" && sums "$(basename "$plugin")") >"$2/SHA256SUMS.txt"
cat "$2/SHA256SUMS.txt"
