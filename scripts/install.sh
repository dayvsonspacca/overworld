#!/usr/bin/env bash
# Installs Overworld: its packages, then links from your config into this clone, so keep the clone.
#   scripts/install.sh [--links]
# --links skips the packages. A file of yours is never overwritten: the script stops and says which one is in the way.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
config="${XDG_CONFIG_HOME:-$HOME/.config}"

fail() {
    echo "overworld: $1" >&2
    exit 1
}

link() {
    local source="$repo/$1" target="$2"

    if [ -L "$target" ] && [ "$(readlink -f "$target")" = "$(readlink -f "$source")" ]; then
        return
    fi
    if [ -e "$target" ] || [ -L "$target" ]; then
        fail "$target already exists; move it away and run this again."
    fi

    mkdir -p "$(dirname "$target")"
    ln -s "$source" "$target"
    echo "linked $target"
}

case "${1:-}" in
    "")
        command -v pacman >/dev/null || fail "packages are installed with pacman, on Arch Linux; elsewhere, install what scripts/packages.txt lists and run this with --links."
        mapfile -t packages < "$repo/scripts/packages.txt"
        sudo pacman -S --needed "${packages[@]}"
        ;;
    --links) ;;
    *) fail "unknown option $1" ;;
esac

link shell "$config/quickshell/overworld"
link hypr "$config/hypr"

# The Chat's agent, for Uniji to find.
agents="$config/uniji/config.toml"
if ! grep -qs '^\[agents\.overworld-chat\]' "$agents"; then
    mkdir -p "$(dirname "$agents")"
    cat >> "$agents" <<END

# Overworld's Chat: Claude that only reads files and the web.
[agents.overworld-chat]
name = "Claude, reading only"
command = "$repo/agents/reader"
END
    echo "added the Chat's agent to $agents"
fi

echo "Overworld is installed. Log out and pick Hyprland at the login screen."
