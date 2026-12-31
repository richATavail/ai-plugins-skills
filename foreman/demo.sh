#!/usr/bin/env bash
# Shows the view with made-up work, in a folder of its own that is deleted at
# the end. Nothing of yours is read or changed: it has a home folder of its own.
#
#   demo.sh            builds what it needs, and opens the view
#   demo.sh --colors   the same with other colors, from a view.toml
#   demo.sh --pictures <folder>   saves the screens there as pictures instead,
#                      for the tour; names after the folder choose some, and
#                      itself, which is not among the rest, needs that
set -euo pipefail
pictures=
if [ "${1-}" = --pictures ]; then
	mkdir -p "$2"
	pictures="$(cd "$2" && pwd)"
	shift 2
fi
cd "$(dirname "$0")"
top="$(cd .. && pwd)"
for one in foreman ledger-pane adversarial-review; do
	echo "Building $one …"
	(cd "$top/$one" && cargo build --release --quiet)
done
[ -z "$pictures" ] || cargo build --release --quiet --example pictures
# A picture shows the folder, so there it is a short one.
room="${TMPDIR:-/tmp}"
[ -z "$pictures" ] || room=/tmp
demo="$(cd "$(mktemp -d "$room/foreman-demo.XXXXXX")" && pwd -P)"
own_home="$HOME"
export HOME="$demo/home"
# The compiler's folders are not needed any more, but git's settings are not
# to be the person's.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
app="$demo/harbor-app"
started=()
finish() {
	for one in "${started[@]}"; do kill "$one" 2>/dev/null || true; done
	# A job outlives its watcher after some minutes. The folder has a name of
	# its own, so this finds none but those of this run.
	case "$demo" in */foreman-demo.*) pkill -f "$demo/home/" 2>/dev/null || true ;; esac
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
[machine]
wait_minutes = 0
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
echo /target >"$app/.gitignore"
mkdir -p "$app/docs"
echo 'A refund is possible for 90 days after the order.' >"$app/docs/refunds-brief.md"
mkdir -p "$app/.claude"
cat >"$app/.claude/foreman.toml" <<'T'
# How everybody works on harbor-app.
[limits]
minutes = 60
[limits.break]
minutes = 5
[handoff]
read = ["docs/refunds-brief.md"]
T
# One's own for this project alone, which git does not get.
echo '/.claude/*.local.toml' >>"$app/.gitignore"
cat >"$app/.claude/foreman.local.toml" <<'T'
[limits.break]
minutes = 10
[context]
tell_at_percent = [50, 70]
T
git_ "$app" add -A && git_ "$app" commit -qm "Begin"
# Asks the program as the plugin does: <what> <more fields>. `chat` says for
# which chat, and `tokens` how much that holds.
chat=demo
tokens=358000
ask() {
	printf '{"session":"%s","folder":"%s","tokens":%s,"window":1000000,%s}' "$chat" "$app" "$tokens" "$2" |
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
# What the tests of the made-up project would print.
tests='for one in totals_are_whole refund_within_90_days refund_after_90_days; do echo "test $one ... ok"; done; echo; echo "test result: ok. 3 passed; 0 failed"'
cases=("A refund on day 90 is refused" "Two refunds at once are both paid" "An order paid in two parts is refunded once")
# A review of a branch: <branch> <open findings> <fixed findings> <what it is of>.
reviewed() {
	local cwd="$demo/$1" began at id
	# They are listed by the second they began in.
	sleep 1
	began="$(printf '{"cwd":"%s","change":{"scope":"commit","commit":"HEAD","base":"main"},"described":"%s"}' "$cwd" "$4" | "$review" tool start)"
	id="$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["run"])' "$began")"
	for ((at = 1; at <= $2 + $3; at++)); do
		printf '{"cwd":"%s","run":"%s","finding":{"id":"F%s","severity":"medium","dimension":"behavior","file":"%s-1.txt","line":1,"summary":"%s","failure_scenario":"A customer does not get the money back","verdict":"confirmed"}}' \
			"$cwd" "$id" "$at" "$1" "${cases[at - 1]}" | "$review" tool note >/dev/null
	done
	printf '{"cwd":"%s","run":"%s","check":{"name":"Behavior","covered":"Every path that moves money"}}' "$cwd" "$id" | "$review" tool note >/dev/null
	printf '{"cwd":"%s","run":"%s","conclusion":{"says":"%s","why":"%s","after":[]}}' \
		"$cwd" "$id" "$([ "$2" = 0 ] && echo ready || echo not_yet)" \
		"$([ "$2" = 0 ] && echo "It does what was asked" || echo "Money can go out twice")" | "$review" tool note >/dev/null
	printf '{"cwd":"%s","action":"finish","run":"%s"}' "$cwd" "$id" | "$review" tool run >/dev/null
	for ((at = 1; at <= $3; at++)); do
		printf '{"cwd":"%s","action":"set","run":"%s","findings":["F%s"],"status":"fixed","resolution":"done"}' "$cwd" "$id" "$at" |
			"$review" tool run >/dev/null || true
	done
}

echo "Making some work …"
piece "Login limits" login 3
run login --piece W-01 --as quick -- true
reviewed login 0 2 "Limit how often a login may fail"
run login --piece W-01 --as full -- true
piece "Guest checkout" guest 5
run guest --piece W-02 --as quick -- true
for one in login guest; do git_ "$app" merge -q --no-ff -m "Bring $one" "$one"; done
tool state '{}'
git -C "$app" branch wave-12
tool piece '{"action":"start_wave","name":"12","branch":"wave-12"}'
piece "Order totals" totals 4 ',"wave":"12"'
run totals --piece W-03 --as quick -- true
reviewed totals 0 0 "Add up orders in whole cents"
git -C "$app" branch -qf wave-12 totals
piece "Refund window" refund 3 ',"kind":"data","tickets":["harbor/app#212"],"read":["docs/refunds-brief.md"]'
run refund --piece W-04 --as quick -- bash -c "$tests"
reviewed refund 1 2 "Refunds within 90 days"
echo more >"$demo/refund/more.txt"
git_ "$demo/refund" add -A && git_ "$demo/refund" commit -qm "Say why a refund is refused"
echo half >"$demo/refund/half.txt"
piece "Search index" search 1 ',"leave_out":{"review":"only a list of words"}'

# What builds left in the worktrees: <branch> <megabytes>.
built() {
	mkdir -p "$demo/$1/target/debug"
	# By this file cargo marks a folder as one that it can make anew.
	echo 'Signature: 8a477f597d28d172789f06886806bc55' >"$demo/$1/target/CACHEDIR.TAG"
	dd if=/dev/zero of="$demo/$1/target/debug/app" bs=1048576 count="$2" 2>/dev/null
}
built login 64
built guest 41
built refund 52

# One question, asked by any agent over MCP.
asked="$({
	printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"1"}}}' \
		'{"jsonrpc":"2.0","method":"notifications/initialized"}'
	printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"record_decision","arguments":{"action":"open","folder":"%s","title":"May a refund go past the 90 days of [the brief](docs/refunds-brief.md:1)?","options":["Never","With a reason","Up to a year"]}}}\n' "$app"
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
tool plan '{"action":"create","name":"Harbor release","about":"All that customers need to order without an account and to get their money back.","rows":[
	{"label":"A","title":"Accounts","done_on":"2026-12-20","links":{"pr":["#198"]}},
	{"label":"B","title":"Refunds","after":["A"],"tickets":["harbor/app#212"],"links":{"design":["docs/refunds-brief.md"]},"target":"1.0","note":"First: customers wait for it"},
	{"label":"C","title":"Search","after":["A"],"target":"1.1"},
	{"label":"D","title":"Reports","after":["C"],"target":"1.0"},
	{"label":"E","title":"Old orders","after":["B"],"target":"1.1","note":"Put off: nobody asked for it yet"}]}'
tool plan '{"action":"begin","row":"B"}'
tool piece '{"action":"change","piece":"W-04","rows":["B"]}'
tool piece '{"action":"change","piece":"W-05","rows":["C"]}'
tool follow_up '{"action":"add","piece":"W-04","what":"close harbor/app#212","when":{"lands":"W-04"}}'
tool follow_up '{"action":"note","piece":"W-04","what":"The lock is per order, not per customer."}'
# One that ended before, and what it left to the next.
ask agents '"told":[{"what":"began","id":"a0","title":"Write the refund window","task":"W-04","model":"opus"},{"what":"ended","id":"a0","how":"completed","has_reported":true,"report":"The window is checked in one place, refund.rs. Not done: orders paid in two parts."}]'
ask agents '"told":[{"what":"began","id":"a1","title":"Fix 3 findings","task":"W-04","model":"opus"},{"what":"began","id":"a2","title":"Write the index","task":"W-05","model":"sonnet","kind":"foreman:worker-120k","reserve":33000},{"what":"sizes","sizes":[{"id":"a1","tokens":144000,"window":200000},{"id":"a2","tokens":61000,"window":1000000}]}]'

(cd "$demo/refund" && "$foreman" note "2 of 3 findings are fixed; the lock is next." >/dev/null)

# Two jobs, of which one waits, and a session that is still there.
(cd "$demo/search" && exec "$foreman" run --piece W-05 --as build --alone --minutes 30 -- sleep 1500 >/dev/null) &
started+=($!)
sleep 1
(cd "$demo/refund" && exec "$foreman" run --piece W-04 --as break --why "a refund without its lock" -- sleep 60 >/dev/null) &
started+=($!)
(while sleep 60; do ask tick '"is_start":false'; done) &
started+=($!)
# A second chat with work of its own; both have names from here on.
second_chat() {
	mkdir -p "$HOME/.claude/sessions"
	local one name
	for one in "demo|Refunds" "docs|Guides"; do
		IFS='|' read -r chat name <<<"$one"
		# Claude Code's own file of a chat; this script stands for its process.
		printf '{"pid":%s,"sessionId":"%s","cwd":"%s","startedAt":%s000,"name":"%s","status":"idle"}' \
			"$$" "$chat" "$app" "$(date +%s)" "$name" >"$HOME/.claude/sessions/$chat.json"
	done
	tokens=122000
	piece "Setup guide" setup 2 ',"leave_out":{"review":"only words"}'
	piece "Refund guide" guide 1
	echo half >"$demo/guide/half.txt"
	ask agents '"told":[{"what":"began","id":"b1","title":"Write the guide","task":"W-07","model":"sonnet"},{"what":"sizes","sizes":[{"id":"b1","tokens":38000,"window":200000}]}]'
	chat=demo tokens=358000
	tool state '{}'
}

# An answer in a file of Claude Code's: <file> <ID> <folder> <model> <day of this
# month> <thousands of tokens that came out>.
answered() {
	printf '{"type":"assistant","timestamp":"%s-%02dT12:00:00Z","cwd":"%s","message":{"id":"%s","model":"claude-%s","usage":{"input_tokens":900,"output_tokens":%s000,"cache_read_input_tokens":%s000}}}\n' \
		"$(date +%Y-%m)" "$5" "$3" "$2" "$4" "$6" "$(($6 * 20))" >>"$1"
}
# What this month's chats cost, in the files that Claude Code would have, for
# somebody who is billed by use.
spending() {
	printf '\n[cost]\ndollars_a_month = 400\ndollars_a_day = 20\n' >>"$HOME/.claude/foreman.toml"
	local site="$demo/docs-site" files="$HOME/.claude/projects/some" day at=0 one chat folder id kind name part
	mkdir -p "$site" "$files"
	for ((day = 1; day <= 10#$(date +%d); day++)); do
		# Some rest at the end of the week.
		case $((day % 7)) in 5 | 6) continue ;; esac
		for one in "demo|$app|90" "docs|$app|35" "site|$site|50"; do
			IFS='|' read -r chat folder part <<<"$one"
			part=$((part + day * 37 % 60))
			answered "$files/$chat.jsonl" "m$((at++))" "$folder" opus-5-6 "$day" "$part"
			mkdir -p "$files/$chat/subagents"
			for one in "r$day|general-purpose|Review of the day|opus-5-6|2" "e$day|Explore|Look around|haiku-5-5|3" \
				"w$day|foreman:worker-120k|Write it|sonnet-5-6|3"; do
				IFS='|' read -r id kind name model times <<<"$one"
				id="$chat-$id"
				# Those whose pieces are known by the record.
				[ "$chat-$kind-$((day % 2))" != demo-foreman:worker-120k-0 ] || id=a1
				[ "$chat-$kind-$((day % 2))" != demo-foreman:worker-120k-1 ] || id=a2
				answered "$files/$chat/subagents/agent-$id.jsonl" "m$((at++))" "$folder" "$model" "$day" $((part * times / 2))
				printf '{"agentType":"%s","description":"%s"}' "$kind" "$name" >"$files/$chat/subagents/agent-$id.meta.json"
			done
		done
	done
	ask cost '"cost":{"usd":0.01,"since":0,"run":1}'
}

# A piece that goes through its steps by itself. What stands in for Claude Code
# only says that a worker is there: nothing of the person's is started.
by_itself() {
	local claude="$demo/claude" said="$HOME/.claude/projects/some"
	# The job that runs alone would hold up the checks of this one.
	kill "${started[0]}" 2>/dev/null || true
	cat >"$claude" <<'T'
#!/bin/sh
case "$1" in
agents) echo '[{"id":"a1b2c3","sessionId":"made-up","pid":1,"state":"working"}]' ;;
--bg) echo 'backgrounded · a1b2c3 · it' ;;
esac
T
	chmod +x "$claude"
	mkdir -p "$said"
	echo '{"type":"assistant","message":{"content":[{"type":"text","text":"I read how a receipt is sent when an order is changed later."}]}}' >"$said/made-up.jsonl"
	cat >>"$HOME/.claude/foreman.toml" <<T

[background]
on = true
program = "$claude"
[workflows.code]
steps = ["format", "quick", "review", "full"]
[steps.format]
command = "true"
[steps.quick]
command = "true"
[steps.review]
run = "receipts-reviewer"
[steps.full]
command = "true"
T
	piece "Receipt emails" receipts 2
	tool piece '{"action":"go_on","piece":"W-06","task":"Send a receipt for every order."}'
	for ((at = 0; at < 40; at++)); do
		ask tick '"is_start":false'
		! "$foreman" worker | grep -q review || break
		sleep 0.5
	done
}

export HOME
cd "$app"
if [ -n "$pictures" ]; then
	# Those with two chats come after the others, which have one.
	# That with costs is the last: the others have none.
	# That of a piece that goes by itself is taken only where it is named, and
	# alone: it would be on the others too.
	of_one=() of_two=() of_cost=() of_itself=()
	for one in "$@"; do
		case "$one" in
		chats | pick) of_two+=("$one") ;;
		spending) of_cost=("$one") ;;
		itself) of_itself=("$one") ;;
		*) of_one+=("$one") ;;
		esac
	done
	[ $# -gt 0 ] || of_two=(chats pick) of_cost=(spending)
	take() { "$top/foreman/target/release/examples/pictures" "$foreman" "$app" "$pictures" "$@"; }
	if [ $# = 0 ] || [ ${#of_one[@]} -gt 0 ]; then take ${of_one[@]+"${of_one[@]}"}; fi
	if [ ${#of_two[@]} -gt 0 ] || [ ${#of_cost[@]} -gt 0 ]; then
		second_chat
	fi
	if [ ${#of_two[@]} -gt 0 ]; then take "${of_two[@]}"; fi
	if [ ${#of_cost[@]} -gt 0 ]; then
		spending
		take "${of_cost[@]}"
	fi
	if [ ${#of_itself[@]} -gt 0 ]; then
		by_itself
		take "${of_itself[@]}"
	fi
else
	second_chat
	"$foreman" view
fi
HOME="$own_home"
