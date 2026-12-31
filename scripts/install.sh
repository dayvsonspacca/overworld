#!/usr/bin/env sh
# Installs the latest release of Overworld for this user, on 64-bit Linux. From then on the app
# updates itself. Run it again to repair the install.
#
#   curl -fsSL https://raw.githubusercontent.com/dayvsonspacca/overworld/main/scripts/install.sh | sh
set -eu

repo="dayvsonspacca/overworld"
asset="overworld-x86_64-linux.tar.gz"
bin="${XDG_BIN_HOME:-$HOME/.local/bin}"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
# Not `overworld`, a name another program already uses.
name="overworld-ide"

if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
    echo "Overworld is only released for 64-bit Linux (x86-64) for now." >&2
    exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
url="https://github.com/$repo/releases/latest/download"
curl -fsSL -o "$work/$asset" "$url/$asset"
curl -fsSL -o "$work/$asset.sha256" "$url/$asset.sha256"
(cd "$work" && sha256sum -c --quiet "$asset.sha256")
tar -xzf "$work/$asset" -C "$work" overworld

mkdir -p "$bin" "$apps"
# Renamed into place, so a running Overworld keeps working until it restarts.
install -m 755 "$work/overworld" "$bin/.$name.new"
mv -f "$bin/.$name.new" "$bin/$name"

cat > "$apps/dev.dayvsonspacca.overworld.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Overworld
Comment=Desktop IDE for AI coding
Exec=$bin/$name
Terminal=false
Categories=Development;IDE;
StartupWMClass=dev.dayvsonspacca.overworld
EOF

echo "Overworld installed in $bin/$name. Open it from the applications menu."
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "To start it from a terminal, add $bin to your PATH." ;;
esac
