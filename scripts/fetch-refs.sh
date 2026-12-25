#!/usr/bin/env bash
# Fetches the pinned reference sources, for reading only, into the temp folder.
# Usage: ./scripts/fetch-refs.sh [name...]     (no names: all of scripts/pins.txt)
# Never run Cargo in them and never copy them into this repository.
set -euo pipefail

pins="$(cd "$(dirname "$0")" && pwd)/pins.txt"
root="${SABLE_REFS_DIR:-${TMPDIR:-/tmp}/sable_sunrise_refs}"
mkdir -p "$root"

fetch() {
    local name=$1 url=$2 sha=$3 dir="$root/$1"
    if [ "$(git -C "$dir" rev-parse --verify --quiet HEAD 2>/dev/null || true)" = "$sha" ]; then
        echo "$name: already at $sha"
        return
    fi
    echo "$name: fetching $sha"
    # Fetch the commit itself: a shallow clone of a branch need not contain it.
    git init --quiet "$dir"
    git -C "$dir" remote add origin "$url" 2>/dev/null || git -C "$dir" remote set-url origin "$url"
    git -C "$dir" fetch --quiet --depth 1 origin "$sha"
    git -C "$dir" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
}

found=0
while IFS='|' read -r name url sha; do
    name=${name//[[:space:]]/} url=${url//[[:space:]]/} sha=${sha//[[:space:]]/}
    [[ -z $name || $name == \#* ]] && continue
    [[ $# -gt 0 && " $* " != *" $name "* ]] && continue
    fetch "$name" "$url" "$sha"
    found=$((found + 1))
done <"$pins"

if [ "$found" -eq 0 ] || { [ $# -gt 0 ] && [ "$found" -ne $# ]; }; then
    echo "error: not every name given is in $pins" >&2
    exit 1
fi
echo "References are in $root"
