# Links the config into this clone and installs the packages.
install *args:
    scripts/install.sh {{args}}

check:
    shellcheck scripts/install.sh agents/reader
    luac -p hypr/hyprland.lua
