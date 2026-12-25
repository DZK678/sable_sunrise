#!/usr/bin/env bash
# Checks and builds the mod against the pinned Sunrise SDK and the pinned bridge.
# The `sunrise-integration` job runs this.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
mod=$root/crates/sable-sunrise

if [ "${CI:-}" != true ]; then
    echo "error: Rust runs only on GitHub Actions (AGENTS.md, rule 1). Push, then: gh run watch" >&2
    exit 1
fi

pin() { awk -F ' *[|] *' -v name="$1" '$1 == name { print $3 }' scripts/pins.txt; }
sunrise=$(pin sunrise)
if ! grep -qx "sunrise = \"$sunrise\"" "$mod/sunrise-mod.toml"; then
    echo "error: scripts/pins.txt and sunrise-mod.toml pin different Sunrise commits" >&2
    exit 1
fi

# `cargo fmt` needs the SDK to resolve the crate, so format the files directly. The other checks
# still run after a failure, so that one push shows everything that is wrong.
formatted=true
find "$mod/src" -name '*.rs' -print0 | xargs -0 rustfmt --check --edition 2024 || formatted=false

# The tool Sunrise publishes with this SDK. The hash is from that release's SHA256SUMS, whose
# signature was checked against Sunrise's release key. Change it together with the pin.
tool_sha256=8b36071422f2174581934d1d7fad070c13d2601952f8e8c5bbe2a7bf64d68712
tools=$HOME/.cache/sable-sunrise/tool-$tool_sha256
if [ ! -x "$tools/cargo-sunrise-mod" ]; then
    mkdir -p "$tools"
    archive=$(mktemp)
    curl --fail --silent --show-error --location --retry 3 --output "$archive" \
        "https://github.com/sunrise-org/sunrise/releases/download/sdk-$sunrise/tool-x86_64-unknown-linux-gnu.tar.xz"
    echo "$tool_sha256  $archive" | sha256sum --check --quiet
    tar -xJf "$archive" -C "$tools"
    rm "$archive"
fi
export PATH="$tools:$PATH"

export SABLE_REFS_DIR="${RUNNER_TEMP:?}/sable_sunrise_refs"
bash scripts/fetch-refs.sh sunrise-neoforge-bridge
bridge=$SABLE_REFS_DIR/sunrise-neoforge-bridge

cd "$mod"
cargo sunrise-mod check --with "$bridge"
cargo sunrise-mod build --with "$bridge"
ls -l target/sunrise-mod/*.smod
"$formatted"
