#!/usr/bin/env bash
# Packs the plugin, with the builds of its program, as people get it.
#
#   package.sh <builds> <licenses> <out.zip>
#
# <builds> holds a folder for each build, named as in hooks/program.ts, with
# the program in it, and <licenses> is the folder ledger-pane/licenses.py filled.
# Prints the zip's SHA-256, which the marketplace names.
set -euo pipefail
builds="$(cd "$1" && pwd)"
licenses="$(cd "$2" && pwd)"
out="$(cd "$(dirname "$3")" && pwd)/$(basename "$3")"
cd "$(dirname "$0")"

if [ -e "$out" ]; then
	echo "There is a $out already." >&2
	exit 1
fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/plugin" "$work/unpacked"

test -s "$licenses/LIBRARIES.txt"
test -s "$licenses/RUST.html"
cp ../../../LICENSE-MIT ../../../LICENSE-APACHE "$work/plugin/"
mkdir -p "$work/plugin/programs/licenses"
cp "$licenses/LIBRARIES.txt" "$licenses/RUST.html" "$work/plugin/programs/licenses/"

# What git tracks, but for what only a developer runs.
git ls-files -z -- . ':!integration' ':!hooks/*.test.ts' ':!hooks/*.test.tsx' ':!package.sh' |
	tar --null --files-from=- --create --file=- | tar --extract --file=- --directory="$work/plugin"

for build in macos-arm64 macos-x86_64 linux-arm64 linux-x86_64 windows-arm64 windows-x86_64; do
	program=ledger-pane
	case "$build" in windows-*) program=ledger-pane.exe ;; esac
	mkdir -p "$work/plugin/programs/$build"
	cp "$builds/$build/$program" "$work/plugin/programs/$build/"
	# GitHub keeps a build without its leave to run.
	chmod 755 "$work/plugin/programs/$build/$program"
done
(cd "$work/plugin" && zip -qrX "$out" .)

# As it comes out at the other end.
unzip -q "$out" -d "$work/unpacked"
test -f "$work/unpacked/.claude-plugin/plugin.json"
test -f "$work/unpacked/LICENSE-MIT"
test "$(find "$work/unpacked/programs" -type f -name 'ledger-pane*' -perm -u+x | wc -l)" -eq 6
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) "$work/unpacked/programs/linux-x86_64/ledger-pane" --version ;;
Darwin-arm64) "$work/unpacked/programs/macos-arm64/ledger-pane" --version ;;
esac
unzip -l "$out" | tail -1
if command -v sha256sum >/dev/null; then sha256sum "$out"; else shasum -a 256 "$out"; fi
