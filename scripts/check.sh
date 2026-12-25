#!/usr/bin/env bash
# Formats, lints and tests the game-independent crates. The `core-and-protocol` job runs this.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${CI:-}" != true ]; then
    echo "error: Rust runs only on GitHub Actions (AGENTS.md, rule 1). Push, then: gh run watch" >&2
    exit 1
fi

# These two crates stay free of the game and the bridge (AGENTS.md, rule 6).
if grep -nEi 'sunrise|git *=' crates/sable-sunrise/crates/*/Cargo.toml; then
    echo "error: sable-core and sable-protocol must not depend on Sunrise or the bridge" >&2
    exit 1
fi

# All of them run, so that one push shows everything that is wrong.
failed=0
cargo fmt --all -- --check || failed=1
cargo clippy -p sable-core -p sable-protocol --all-targets -- -D warnings || failed=1
cargo test -p sable-core -p sable-protocol || failed=1
exit "$failed"
