pragma Singleton

import Quickshell
import QtQuick

// Serra: plum and apricot, light or dark with the system.
Singleton {
    id: root

    readonly property bool dark: Application.styleHints.colorScheme !== Qt.ColorScheme.Light

    readonly property color background: dark ? "#2a1a32" : "#fffafa"
    readonly property color raised: dark ? "#362340" : "#f5ebef"
    readonly property color selected: dark ? "#5b3557" : "#ecd3dc"
    readonly property color text: dark ? "#fdf1ea" : "#33182f"
    readonly property color muted: dark ? "#cdb3c3" : "#6a4c60"
    readonly property color line: dark ? "#513a5a" : "#e2cfd8"
    readonly property color accent: dark ? "#ffb27a" : "#b23a52"
    // The accent under the cursor. It goes away from the text on it, which stays readable.
    readonly property color accentLit: dark ? Qt.lighter(accent, 1.18) : Qt.darker(accent, 1.18)
    readonly property color accentText: dark ? "#35162b" : "#fffafa"
    readonly property color danger: dark ? "#ffa3a3" : "#a8202f"

    // Glass sits over the wallpaper and blurs it; a card is a lighter patch on it.
    readonly property color glass: dark ? "#ee3a2245" : "#eafff6f5"
    readonly property color edge: dark ? "#24ffffff" : "#265a2448"
    readonly property color card: dark ? "#17ffffff" : "#1c5a2448"
    readonly property color track: dark ? "#25ffffff" : "#265a2448"
    // What a button without a color of its own gets under the cursor. It shows over a card, where `selected` is lost,
    // and over `track`, which a button with text rests on.
    readonly property color hover: dark ? "#35ffffff" : "#4a5a2448"
    readonly property color bar: dark ? "#8c2a1630" : "#a6ffffff"

    readonly property var sky: dark ? ["#2c1c48", "#8a3d6b", "#f08a6c", "#ffcf8f"] : ["#8fbfe8", "#c3d8ee", "#fbdcd0", "#fff0d8"]
    readonly property var hills: dark ? ["#b9587a", "#93456f", "#6f3561", "#4f2851", "#351c3f", "#22122c"] : ["#c9b3cf", "#a991bb", "#8a76a6", "#6b6492", "#4c5179", "#34405f"]
    readonly property color sun: dark ? "#fff0c4" : "#fffdf2"

    readonly property string sans: regular.name
    readonly property string mono: "JetBrainsMono Nerd Font"

    // The font is a variable one, which Qt gives no weight by font.weight.
    readonly property var strong: ({wght: 620})

    readonly property int small: 13
    readonly property int body: 15
    readonly property int title: 22

    readonly property int radius: 8
    readonly property int radiusLarge: 14
    readonly property int radiusPanel: 22

    readonly property int barHeight: 30

    FontLoader {
        id: regular

        source: "fonts/HankenGrotesk.ttf"
    }

    FontLoader {
        source: "fonts/HankenGrotesk-Italic.ttf"
    }
}
