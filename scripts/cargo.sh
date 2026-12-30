#!/usr/bin/env bash
# Runs cargo one at a time, at low priority. Several agents share this checkout
# and the machine cannot hold parallel builds.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$root/target"
exec flock "$root/target/.cargo-turn.lock" nice -n 15 ionice -c 3 cargo "$@"
