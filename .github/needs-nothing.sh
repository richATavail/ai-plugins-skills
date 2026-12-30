#!/usr/bin/env bash
# Fails when a build of a plugin's program needs a library that a computer may
# lack, or a newer macOS than the plugin says it runs on.
#
#   needs-nothing.sh <program> [<cargo's target folder>]
#
# The folder is given for a program that has SQLite in it, which is looked at
# too.
set -euo pipefail
program="$1"
target="${2-}"
test -s "$program"

case "$(uname -s)" in
Darwin)
	otool -L "$program"
	if otool -L "$program" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/)'; then
		echo "It needs a library that is not the system's." >&2
		exit 1
	fi
	otool -l "$program" | grep -A 4 -E 'LC_BUILD_VERSION|LC_VERSION_MIN' |
		grep -E '(minos|version) 11\.0'
	if [ -z "$target" ]; then exit 0; fi
	# The linker only warns when SQLite was built for a newer macOS.
	sqlite="$(find "$target" -name libsqlite3.a)"
	test -n "$sqlite"
	while read -r library; do
		built="$(otool -l "$library" | grep -E '^ +(minos|version) [0-9]' | sort -u)"
		echo "SQLite: $built"
		if ! grep -qE ' 11\.0$' <<<"$built" || grep -vE ' 11\.0$' <<<"$built"; then
			echo "SQLite was built for a newer macOS." >&2
			exit 1
		fi
	done <<<"$sqlite"
	;;
Linux)
	file "$program"
	# By itself, so that its failure is not taken for an answer.
	dynamic="$(readelf --dynamic "$program")"
	if grep NEEDED <<<"$dynamic"; then
		echo "It needs a library." >&2
		exit 1
	fi
	;;
*)
	# The names of the libraries it asks for are in it as they are, each with
	# nothing after it. One with a comma is told to rundll32, and what stands
	# before it in the program may read as a part of its name.
	names="$(grep -aoiE '[a-z0-9_.-]+\.dll,?' "$program" | grep -v ',$' | tr '[:upper:]' '[:lower:]' | sort -u)"
	echo "$names"
	# Those every Windows has. Microsoft's C library is not one.
	system='^(advapi32|api-ms-win-core-[a-z0-9-]+|bcryptprimitives|dbghelp|kernel32|ntdll|oleaut32|pdh|powrprof|psapi|shell32|user32|userenv)\.dll$'
	grep -q '^kernel32\.dll$' <<<"$names"
	if grep -vE "$system" <<<"$names"; then
		echo "It needs a library that a computer may lack." >&2
		exit 1
	fi
	;;
esac
