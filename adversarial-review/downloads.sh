#!/usr/bin/env bash
# Makes what a release has beside the plugin's zip: the program for each system
# by itself, the checksums of everything, and the release's text.
#
#   downloads.sh <builds> <licenses> <plugin's zip> <folder>
#
# <builds> and <licenses> are as for the plugin's package.sh, which made the zip.
# The version is the zip's. The folder is made, and gets the downloads,
# SHA256SUMS.txt and notes.md, which is RELEASE.md filled in.
set -euo pipefail
builds="$(cd "$1" && pwd)"
licenses="$(cd "$2" && pwd)"
plugin="$(cd "$(dirname "$3")" && pwd)/$(basename "$3")"
if [ -e "$4" ]; then
	echo "There is a $4 already." >&2
	exit 1
fi
mkdir -p "$4"
out="$(cd "$4" && pwd)"
cd "$(dirname "$0")"
work="$(mktemp -d)"
is_done=
# What a run that failed had made is not left to be taken for a release's.
trap 'rm -rf "$work"; if [ -z "$is_done" ]; then rm -rf "${out:?}"; fi' EXIT
mkdir "$work/unpacked"
# A Mac would put files of its own beside each in an archive.
export COPYFILE_DISABLE=1

told() {
	unzip -p "$plugin" .claude-plugin/plugin.json |
		python3 -c "import json, sys; print($1)"
}
version="$(told 'json.load(sys.stdin)["version"]')"
needs="$(told 'json.load(sys.stdin)["engines"]["claude-code"].removeprefix(">=")')"

for build in macos-arm64 macos-x86_64 linux-arm64 linux-x86_64 windows-arm64 windows-x86_64; do
	name="adversarial-review-$version-$build"
	program=adversarial-review
	case "$build" in windows-*) program=adversarial-review.exe ;; esac
	mkdir -p "$work/$name/licenses"
	cp "$builds/$build/$program" "$work/$name/"
	# GitHub keeps a build without its leave to run.
	chmod 755 "$work/$name/$program"
	cp ../LICENSE-MIT ../LICENSE-APACHE "$work/$name/"
	cp "$licenses/LIBRARIES.txt" "$licenses/RUST.html" "$work/$name/licenses/"
	# And as it comes out at the other end.
	case "$build" in
	windows-*)
		(cd "$work" && zip -qrX "$out/$name.zip" "$name")
		unzip -q "$out/$name.zip" -d "$work/unpacked"
		;;
	*)
		tar -czf "$out/$name.tar.gz" -C "$work" "$name"
		tar -xzf "$out/$name.tar.gz" -C "$work/unpacked"
		;;
	esac
	test -x "$work/unpacked/$name/$program"
	if ! unzip -p "$plugin" "programs/$build/$program" |
		cmp -s - "$work/unpacked/$name/$program"; then
		echo "The program for $build is not the one in the plugin's zip." >&2
		exit 1
	fi
	test -s "$work/unpacked/$name/licenses/LIBRARIES.txt"
done
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) here=linux-x86_64 ;;
Darwin-arm64) here=macos-arm64 ;;
*) here= ;;
esac
if [ -n "$here" ]; then
	said="$("$work/unpacked/adversarial-review-$version-$here/adversarial-review" --version)"
	if [ "$said" != "adversarial-review $version" ]; then
		echo "The plugin is $version, and the program says it is $said." >&2
		exit 1
	fi
fi

if ! grep -qxF "**New in $version**" RELEASE.md; then
	echo "RELEASE.md does not say what is new in $version." >&2
	exit 1
fi
sed -e "s/@VERSION@/$version/g" -e "s/@NEEDS@/$needs/g" RELEASE.md >"$out/notes.md"
if grep -n '@[A-Z]*@' "$out/notes.md"; then
	echo "RELEASE.md has a mark that nothing fills in." >&2
	exit 1
fi
# Every file the text names is there, and every download is named.
diff <(grep -oE "\`adversarial-review-$version-[a-z0-9_-]+\.(zip|tar\.gz)\`" "$out/notes.md" | tr -d '`' | sort -u) \
	<(cd "$out" && ls | grep '^adversarial-review-' | sort) || {
	echo "RELEASE.md and the downloads do not name the same files." >&2
	exit 1
}

cp "$plugin" "$work/adversarial-review.zip"
sums() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
{
	(cd "$out" && sums adversarial-review-*)
	(cd "$work" && sums adversarial-review.zip)
} >"$out/SHA256SUMS.txt"
is_done=1
cat "$out/SHA256SUMS.txt"
