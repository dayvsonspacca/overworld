#!/usr/bin/env bash
# Renders a scene without opening a window: scripts/snap.sh SCENE [dark|light] [WxH] [extra flags]
# Prints the PNG's path. Build first with scripts/cargo.sh build -p overworld.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
scene="$1" theme="${2:-dark}" size="${3:-1280x800}"
shift $(($# < 3 ? $# : 3))
mkdir -p "$root/target/snaps"
out="$root/target/snaps/$scene-$theme-$size.png"
"$root/target/debug/overworld" --snap "$out" --scene "$scene" --theme "$theme" --size "$size" --scale 1.5 --settle "$@" 2>&1 |
  grep -vE '^rune: (running headless|[0-9]+ frames|frame cpu|animating)' >&2 || true
echo "$out"
