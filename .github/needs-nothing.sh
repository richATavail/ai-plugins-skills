#!/usr/bin/env bash
# Fails when a build of ledger-pane needs a library that a computer may lack,
# or a newer macOS than the plugin says it runs on.
set -euo pipefail
program="$1"

case "$(uname -s)" in
Darwin)
	otool -L "$program"
	if otool -L "$program" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/)'; then
		echo "It needs a library that is not the system's." >&2
		exit 1
	fi
	otool -l "$program" | grep -A 4 -E 'LC_BUILD_VERSION|LC_VERSION_MIN' |
		grep -E '(minos|version) 11\.0'
	;;
Linux)
	file "$program"
	if readelf --dynamic "$program" | grep NEEDED; then
		echo "It needs a library." >&2
		exit 1
	fi
	;;
*)
	# The names of the libraries it asks for are in it as they are.
	names="$(grep -aoiE '[a-z0-9_.-]+\.dll' "$program" | tr '[:upper:]' '[:lower:]' | sort -u)"
	echo "$names"
	if grep -E '^(vcruntime|msvcp|ucrtbase|api-ms-win-crt)' <<<"$names"; then
		echo "It needs Microsoft's C library." >&2
		exit 1
	fi
	;;
esac
