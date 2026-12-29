#!/usr/bin/env bash
# Every check of the program and all the tests it runs, at a low priority. Ends
# at the first that fails.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
cargo fmt -- --check
for program in ledger-pane adversarial-review foreman; do
	(cd "../$program" && nice -n 10 cargo build)
done
nice -n 10 cargo clippy --all-targets -- -D warnings
nice -n 10 cargo test --no-fail-fast
RUSTDOCFLAGS="-D warnings" nice -n 10 cargo doc --no-deps
