#!/usr/bin/env bash
# Checks what this branch changed, and what contains it: format, lints, tests
# and documentation of the programs, and the tests of the plugins. It is the
# quick check of a piece of work; before a release everything is checked.
#
# Usage: ./check-changed.sh [<branch>]   what to compare with; main without it
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
# Other work goes on beside this, so it takes a part of the computer: so many
# groups of tests at once, of so many threads each, all with low priority.
groups_at_once=${CHECK_GROUPS:-4}
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-3}"
renice 10 -p $$ >/dev/null 2>&1 || true
# Set in a job of foreman, whose tests start jobs of their own and would take
# themselves for a part of this one.
unset FOREMAN_JOB

against=${1:-main}
base=$(git merge-base HEAD "$against")
changed=$({
	git diff --name-only "$base"
	git ls-files --others --exclude-standard
} | sort -u)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
names=()
pids=()
failed=0

# Whether a file was changed whose path matches.
touches() { grep -qE "$1" <<<"$changed"; }

# Refuses a commit of the branch whose message names a co-author or a session,
# and does so before any check begins: once it is pushed, nothing can change it.
messages() {
	local commits commit message line bad=0
	# What the other branch has is out already, whatever they parted at.
	commits=$(git rev-list --reverse HEAD --not "$against")
	for commit in $commits; do
		# Read whole first: a grep that stops early would break the pipe of git,
		# and the commit would pass. -a, as a stray byte must not hide the line.
		message=$(git log -1 --format=%B "$commit")
		line=$(LC_ALL=C grep -aiE \
			'^(Co-Authored-By:|Claude-Session:)|Generated with \[Claude Code\]' \
			<<<"$message") || continue
		echo "FAILED  commit $(git rev-parse --short "$commit"):" \
			"its message has the line \"${line%%$'\n'*}\""
		bad=1
	done
	[ "$bad" -eq 0 ] && return
	echo "Take it out before this goes anywhere:" \
		"nothing can change it once it is pushed."
	exit 1
}

# Begins a check beside the others.
start() {
	local name=$1
	shift
	(
		set -e
		SECONDS=0
		trap 'echo "$SECONDS" >"$out/$name.seconds"' EXIT
		"$@"
	) >"$out/$name" 2>&1 </dev/null &
	names+=("$name")
	pids+=($!)
}

# Waits for all that were begun, and shows what the failed ones said.
finish() {
	local at
	for at in ${pids[@]+"${!pids[@]}"}; do
		if wait "${pids[$at]}"; then
			echo "ok      ${names[$at]}, $(cat "$out/${names[$at]}.seconds") s"
			if [ -s "$out/${names[$at]}.again" ]; then
				echo "        failed beside the others, and passed alone:"
				sed 's/^/        /' "$out/${names[$at]}.again"
			fi
		else
			failed=1
			echo "FAILED  ${names[$at]}"
			grep -E '^error|panicked|FAILED|^not ok|✗|✘|\(fail\)' -A6 "$out/${names[$at]}" | head -80 || true
			echo "--- its end"
			tail -40 "$out/${names[$at]}"
		fi
	done
	names=()
	pids=()
}

# Lints and documentation of a program, in a build folder of their own, so that
# they do not wait for its tests or make them wait.
lints() {
	cd "$1"
	export CARGO_TARGET_DIR=target/lints
	cargo fmt -- --check
	nice -n 10 cargo clippy --locked --all-targets -- -D warnings
	RUSTDOCFLAGS="-D warnings" nice -n 10 cargo doc --locked --no-deps --document-private-items
}

# The tests of a program: built once, and then its groups, a few at a time. Not by
# cargo, which would link the program anew for each, so that the others miss it.
# Some go by the clock and fail on a busy computer, so a group that failed runs
# once more by itself, and what counts is that; a real fault fails there too.
tests() {
	cd "$1"
	nice -n 10 cargo test --locked --no-run 2>&1 | tee "$out/$1.build"
	local exe at bad=0 count=0 pids=() exes=()
	while read -r exe; do
		count=$((count + 1))
		while [ "$(jobs -rp | wc -l)" -ge "$groups_at_once" ]; do sleep 0.2; done
		"$exe" >"$out/$1.group$count" 2>&1 &
		pids+=($!)
		exes+=("$exe")
	done < <(sed -nE 's/^ *Executable .* \((.*)\)$/\1/p' "$out/$1.build")
	[ "$count" -gt 0 ] || { echo "error: no tests of $1 were found"; return 1; }
	for at in "${!pids[@]}"; do
		if wait "${pids[$at]}"; then continue; fi
		cat "$out/$1.group$((at + 1))"
		echo "--- the same group by itself"
		if "${exes[$at]}" --test-threads 4; then
			sed -nE 's/^test (.*) \.\.\. FAILED$/\1/p' "$out/$1.group$((at + 1))" >>"$out/$1-tests.again"
		else
			bad=1
		fi
	done
	return $bad
}

# Every check of a program. The programs take turns: some of their tests go by
# the clock, and fail where the computer is too busy.
program() {
	start "$1-lints" lints "$1"
	start "$1-tests" tests "$1"
	finish
}

# What Claude Code itself checks of a plugin.
plugin() {
	claude plugin validate "plugins/claude-code/$1"
	if compgen -G "plugins/claude-code/$1/hooks/*.test.ts*" >/dev/null; then
		claude plugin test "plugins/claude-code/$1"
	fi
}

echo "Changed since ${base:0:9}: $(grep -c . <<<"$changed" || true) files"
messages

# foreman has the other programs built in, and all of them the frame.
if touches '^tool-screen/'; then program tool-screen; fi
if touches '^(ledger-pane|tool-screen|contract/ledger-pane)/'; then program ledger-pane; fi
if touches '^(adversarial-review|tool-screen|contract/adversarial-review)/'; then program adversarial-review; fi
if touches '^(foreman|ledger-pane|adversarial-review|tool-screen|contract)/'; then program foreman; fi
if touches '^plugin-check/'; then program plugin-check; fi
for folder in plugins/claude-code/*/; do
	name=$(basename "$folder")
	if touches "^(plugins/claude-code/$name|contract/$name)/"; then start "plugin-$name" plugin "$name"; fi
done

# These run the programs, so only once nothing builds them any more.
if touches '^(plugins/|plugin-tests/|contract/|(ledger-pane|adversarial-review|foreman)/src/)'; then
	start plugin-tests plugin-tests/check.sh
fi
finish
exit $failed
