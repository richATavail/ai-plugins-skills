#!/usr/bin/env bash
# Packs the plugin, with the builds of its program, as people get it.
#
#   package.sh <builds> <licenses> <out.zip>
#
# <builds> holds a folder for each build, named as in hooks/program.ts, with
# the program in it, and <licenses> is the folder adversarial-review/licenses.py filled.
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
git ls-files -z -- . ':!integration' ':!hooks/*.test.ts' ':!hooks/*.test.tsx' ':!package.sh' \
	':!skills/adversarial-review/scripts' |
	tar --null --files-from=- --create --file=- | tar --extract --file=- --directory="$work/plugin"

for build in macos-arm64 macos-x86_64 linux-arm64 linux-x86_64 windows-arm64 windows-x86_64; do
	program=adversarial-review
	case "$build" in windows-*) program=adversarial-review.exe ;; esac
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
test -f "$work/unpacked/skills/adversarial-review/SKILL.md"
test "$(find "$work/unpacked/programs" -type f -name 'adversarial-review*' -perm -u+x | wc -l)" -eq 6
version="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' \
	"$work/unpacked/.claude-plugin/plugin.json")"
said=
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) said="$("$work/unpacked/programs/linux-x86_64/adversarial-review" --version)" ;;
Darwin-arm64) said="$("$work/unpacked/programs/macos-arm64/adversarial-review" --version)" ;;
esac
if [ -n "$said" ] && [ "$said" != "adversarial-review $version" ]; then
	echo "The plugin is $version, and the program says it is $said." >&2
	exit 1
fi
unzip -l "$out" | tail -1
if command -v sha256sum >/dev/null; then sha256sum "$out"; else shasum -a 256 "$out"; fi
