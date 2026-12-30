#!/usr/bin/env bash
# Proves the whole path against the real Claude, without a window: a thread changes a line in its
# own worktree and the change is merged into main. Spends a little of the signed-in account.
#
#   scripts/prove-engine.sh [--download]
#
# Uses a temporary repository and data folder. Claude's adapter is borrowed from the development
# data folder when it is there; `--download` fetches it again.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
installed="$HOME/.local/share/overworld-ide/adapter"
# Not in /tmp: it is in RAM, and the agent may write there without asking.
mkdir -p "$HOME/.cache"
work="$(mktemp -d "$HOME/.cache/overworld-prove.XXXXXX")"
trap 'rm -rf "$work"' EXIT

mkdir "$work/data" "$work/repo"
if [[ "${1:-}" != "--download" && -d "$installed" ]]; then
  ln -s "$installed" "$work/data/adapter"
fi
git -C "$work/repo" init -q -b main
git -C "$work/repo" config user.name "Overworld"
git -C "$work/repo" config user.email "overworld@example.com"
echo "Hello" > "$work/repo/greeting.txt"
git -C "$work/repo" add -A
git -C "$work/repo" commit -qm "initial"

"$root/scripts/cargo.sh" build -q -p overworld-engine --example drive
"$root/target/debug/examples/drive" --model haiku "$work/data" \
  add "$work/repo" \
  new "Change the word Hello to Goodbye in greeting.txt. Nothing else." \
  diff worktrees deliver "Say goodbye" diff worktrees

echo
echo "=== main"
git -C "$work/repo" log --oneline main
cat "$work/repo/greeting.txt"
[[ "$(cat "$work/repo/greeting.txt")" == "Goodbye" ]]
