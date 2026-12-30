#!/usr/bin/env bash
# Runs cargo one at a time, at low priority and under a hard memory cap. Several
# agents share this checkout, and a build without a cap has frozen the machine:
# past the cap the kernel stops the build, never the desktop.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cap_mb="${OVERWORLD_BUILD_MB:-4096}"
spare_mb=2048
mkdir -p "$root/target"

exec 9>"$root/target/.cargo-turn.lock"
flock 9

run=(nice -n 15 ionice -c 3 cargo "$@")
if [[ "$(uname -s)" == Linux ]]; then
    free_mb="$(awk '/^MemAvailable:/ { print int($2 / 1024) }' /proc/meminfo)"
    if ((free_mb < cap_mb + spare_mb)); then
        echo "cargo.sh: only ${free_mb} MB free, a build needs $((cap_mb + spare_mb)) MB. Close something and try again." >&2
        exit 75
    fi
    run=(systemd-run --user --scope --quiet --collect
        -p "MemoryMax=${cap_mb}M" -p MemorySwapMax=0 -p CPUWeight=20 -- "${run[@]}")
fi
exec "${run[@]}"
