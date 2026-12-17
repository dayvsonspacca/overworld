# Overworld

A Linux desktop for developers with AI at its center, made of parts that work together and also on their own. It is QML on [Quickshell](https://quickshell.org) over Hyprland, with nothing to compile.

![The Chat and the controls over the wallpaper's hills](.github/assets/desktop.png)

| Part | Where | What it is |
| --- | --- | --- |
| Shell | `shell/` | Menu bar, Dock, search, controls, notices, lock screen and screenshots |
| Chat | `shell/chat`, `shell/acp` | A window to talk to Claude about anything, also reached from the search |
| Hyprland | `hypr/` | Windows, shortcuts and blur |
| Reader | `agents/reader` | Claude limited to reading files and the web, which is what the Chat talks to |

It follows the system's light or dark preference, which the controls switch.

## Install

On Arch Linux:

```sh
git clone https://github.com/dayvsonspacca/overworld.git
overworld/scripts/install.sh
```

Then log out and pick Hyprland at the login screen. The config is linked into the clone, so keep it.

The Chat also needs [Uniji](https://github.com/non-identifie/uniji), which serves agents on your machine over [ACP](https://agentclientprotocol.com). With `uniji` in `~/.local/bin` or the `PATH`:

```sh
uniji agent add claude-acp
```

## Use

| Keys | |
| --- | --- |
| Super | Search: open an app, or ask the Chat what you typed |
| Super+C | Chat |
| Super+A | Controls, calendar and notices |
| Super+L | Lock |
| Print, Shift+Print | Picture of a part of the screen, or all of it |
| Super+T, Super+E | Terminal, files |
| Super+W, Super+F | Close the window, float it |
| Super+1 to 0 | Workspaces; with Shift, takes the window there |

Anything can hand the Chat a question:

```sh
qs -c overworld ipc call chat ask "What is using port 8080?"
```

## Your own settings

| File | What it holds |
| --- | --- |
| `~/.config/overworld/hyprland.lua` | Hyprland settings for this machine, such as its keyboard layout and monitors; it runs last |
| `~/.config/overworld/dock.json` | The apps kept in the Dock, which its menu also changes |
| `~/.config/overworld/icons` | Your own icons for apps, PNG or SVG, each named as the `Icon` of the app's desktop entry: `kitty.png` |

## License

[MIT](LICENSE). Hanken Grotesk is under the [OFL](shell/theme/fonts/OFL.txt).
