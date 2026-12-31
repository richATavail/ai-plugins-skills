#!/usr/bin/env bash
# Every check of the program and all the tests it runs, at a low priority. Ends
# at the first that fails. The lock files are held to, as on GitHub: a version
# that was set in a program and not here is found before it is pushed.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
cargo fmt -- --check
for program in ledger-pane adversarial-review foreman; do
	(cd "../$program" && nice -n 10 cargo build --locked)
done
nice -n 10 cargo clippy --locked --all-targets -- -D warnings
nice -n 10 cargo test --locked --no-fail-fast
RUSTDOCFLAGS="-D warnings" nice -n 10 cargo doc --locked --no-deps
