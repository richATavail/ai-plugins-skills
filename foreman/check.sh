#!/usr/bin/env bash
# Every check of the program, at a low priority. Ends at the first that fails.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
cargo fmt -- --check
nice -n 10 cargo clippy --locked --all-targets -- -D warnings
nice -n 10 cargo test --locked --no-fail-fast
RUSTDOCFLAGS="-D warnings" nice -n 10 cargo doc --locked --no-deps
