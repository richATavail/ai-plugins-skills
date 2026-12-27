#!/usr/bin/env bash
# Shows the view with made-up work, in a folder of its own that is deleted at
# the end. Nothing of yours is read or changed: it has a home folder of its own.
#
#   demo.sh            builds what it needs, and opens the view
#   demo.sh --colors   the same with other colors, from a view.toml
set -euo pipefail
cd "$(dirname "$0")"
top="$(cd .. && pwd)"
for one in foreman ledger-pane adversarial-review; do
	echo "Building $one …"
	(cd "$top/$one" && cargo build --release --quiet)
done
demo="$(cd "$(mktemp -d "${TMPDIR:-/tmp}/foreman-demo.XXXXXX")" && pwd -P)"
own_home="$HOME"
export HOME="$demo/home"
# The compiler's folders are not needed any more, but git's settings are not
# to be the person's.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
app="$demo/harbor-app"
started=()
finish() {
	for one in "${started[@]}"; do kill "$one" 2>/dev/null || true; done
	wait 2>/dev/null || true
	# Its own folder alone, made above.
	case "$demo" in */foreman-demo.*) rm -rf "$demo" ;; esac
}
trap finish EXIT
for one in foreman ledger-pane adversarial-review; do
	mkdir -p "$HOME/.claude/$one/bin"
	cp "$top/$one/target/release/$one" "$HOME/.claude/$one/bin/"
done
foreman="$HOME/.claude/foreman/bin/foreman"
ledger="$HOME/.claude/ledger-pane/bin/ledger-pane"
review="$HOME/.claude/adversarial-review/bin/adversarial-review"
cat >"$HOME/.claude/foreman.toml" <<'T'
[after_landing]
do = ["Close its tickets"]
T
printf '[agents]\nmay_start = true\n' >"$HOME/.claude/adversarial-review.toml"
if [ "${1-}" = --colors ]; then
	cat >"$HOME/.claude/foreman/view.toml" <<'T'
background = "#1a1b2e"

[colors]
top       = { text = "#c0caf5", bold = true }
landed    = "bright-green"
committed = "#7dcfff"
border    = { text = "#44475a", dim = false }
selected  = { text = "black", background = "magenta", bold = true }
T
fi

git_() { git -C "$1" -c user.name=Pat -c user.email=pat@example.invalid "${@:2}"; }
mkdir -p "$app"
git -C "$app" init -q -b main
echo '# harbor-app' >"$app/README.md"
git_ "$app" add -A && git_ "$app" commit -qm "Begin"
# Asks the program as the plugin does: <what> <more fields>.
ask() {
	printf '{"session":"demo","folder":"%s","tokens":358000,"window":1000000,%s}' "$app" "$2" |
		"$foreman" plugin "$1" >/dev/null
}
tool() { ask tool "\"tool\":\"$1\",\"input\":$2"; }
# A piece with some commits: <name> <branch> <commits> <more fields>.
piece() {
	git -C "$app" worktree add -q -b "$2" "$demo/$2" main
	tool piece "{\"action\":\"start\",\"name\":\"$1\",\"worktree\":\"$demo/$2\"${4-}}"
	for ((at = 1; at <= $3; at++)); do
		echo "$at" >"$demo/$2/$2-$at.txt"
		git_ "$demo/$2" add -A && git_ "$demo/$2" commit -qm "$1, part $at"
	done
}
run() { (cd "$demo/$1" && "$foreman" run "${@:2}" >/dev/null || true); }
# A review of a branch: <branch> <open findings> <fixed findings>.
reviewed() {
	local cwd="$demo/$1" began at id
	began="$(printf '{"cwd":"%s","change":{"scope":"commit","commit":"HEAD","base":"main"},"described":"it"}' "$cwd" | "$review" tool start)"
	id="$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["run"])' "$began")"
	for ((at = 1; at <= $2 + $3; at++)); do
		printf '{"cwd":"%s","run":"%s","finding":{"id":"F%s","severity":"medium","dimension":"d","file":"%s-1.txt","line":1,"summary":"A case is missing","failure_scenario":"It fails","verdict":"confirmed"}}' \
			"$cwd" "$id" "$at" "$1" | "$review" tool note >/dev/null
	done
	printf '{"cwd":"%s","run":"%s","check":{"name":"all","covered":"all"}}' "$cwd" "$id" | "$review" tool note >/dev/null
	printf '{"cwd":"%s","run":"%s","conclusion":{"says":"%s","why":"It does what was asked","after":[]}}' \
		"$cwd" "$id" "$([ "$2" = 0 ] && echo ready || echo not_yet)" | "$review" tool note >/dev/null
	printf '{"cwd":"%s","action":"finish","run":"%s"}' "$cwd" "$id" | "$review" tool run >/dev/null
	for ((at = 1; at <= $3; at++)); do
		printf '{"cwd":"%s","action":"set","run":"%s","findings":["F%s"],"status":"fixed","resolution":"done"}' "$cwd" "$id" "$at" |
			"$review" tool run >/dev/null || true
	done
}

echo "Making some work …"
piece "Login limits" login 3
run login --piece W-01 --as quick -- true
reviewed login 0 2
run login --piece W-01 --as full -- true
piece "Guest checkout" guest 5
run guest --piece W-02 --as quick -- true
for one in login guest; do git_ "$app" merge -q --no-ff -m "Bring $one" "$one"; done
tool state '{}'
git -C "$app" branch wave-12
tool piece '{"action":"start_wave","name":"12","branch":"wave-12"}'
piece "Order totals" totals 4 ',"wave":"12"'
run totals --piece W-03 --as quick -- true
reviewed totals 0 0
git -C "$app" branch -qf wave-12 totals
piece "Refund window" refund 3 ',"kind":"data","tickets":["ha-212"],"read":["docs/refunds-brief.md"]'
run refund --piece W-04 --as quick -- true
reviewed refund 1 2
echo more >"$demo/refund/more.txt"
git_ "$demo/refund" add -A && git_ "$demo/refund" commit -qm "Say why a refund is refused"
echo half >"$demo/refund/half.txt"
piece "Search index" search 1 ',"leave_out":{"review":"only a list of words"}'

# One question, asked by any agent over MCP.
asked="$({
	printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"1"}}}' \
		'{"jsonrpc":"2.0","method":"notifications/initialized"}'
	printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"record_decision","arguments":{"action":"open","folder":"%s","title":"May a refund go past 90 days?","options":["Never","With a reason","Up to a year"]}}}\n' "$app"
	at=3
	while IFS='|' read -r tracker id title status; do
		printf '{"jsonrpc":"2.0","id":%s,"method":"tools/call","params":{"name":"record_ticket","arguments":{"folder":"%s","tracker":"%s","id":"%s","title":"%s","status":"%s"}}}\n' \
			"$((at++))" "$app" "$tracker" "$id" "$title" "$status"
	done <<'T'
github|harbor/app#212|Refund rounding is off by a cent|open
jira|HA-41|Tell customers why a refund is refused|In Review
T
	sleep 1
} | "$ledger" mcp)"
question="$(grep -oE 'D-[A-Z0-9]{4}' <<<"$asked" | head -1 || true)"
if [ -n "$question" ]; then
	tool piece "{\"action\":\"change\",\"piece\":\"W-04\",\"waits_for\":[\"$question\"]}"
fi
tool follow_up '{"action":"add","piece":"W-04","what":"close ha-212","when":{"lands":"W-04"}}'
tool follow_up '{"action":"note","piece":"W-04","what":"The lock is per order, not per customer."}'
ask agents '"told":[{"what":"began","id":"a1","title":"Fix 3 findings","task":"W-04","model":"opus"},{"what":"began","id":"a2","title":"Write the index","task":"W-05","model":"sonnet","kind":"foreman:worker-120k","reserve":33000},{"what":"sizes","sizes":[{"id":"a1","tokens":144000,"window":200000},{"id":"a2","tokens":61000,"window":1000000}]}]'

# Two jobs, of which one waits, and a session that is still there.
(cd "$demo/search" && exec "$foreman" run --piece W-05 --as build --alone --minutes 30 -- sleep 1500 >/dev/null) &
started+=($!)
sleep 1
(cd "$demo/refund" && exec "$foreman" run --piece W-04 --as break --why "a refund without its lock" -- sleep 60 >/dev/null) &
started+=($!)
(while sleep 60; do ask tick '"is_start":false'; done) &
started+=($!)
export HOME
cd "$app"
"$foreman" view
HOME="$own_home"
