import Quickshell.Io
import Quickshell.Services.SystemTray
import QtQuick
import qs.desk
import qs.theme

// An app that runs in the background.
BarItem {
    id: root

    required property SystemTrayItem modelData

    readonly property var entry: Apps.entry(modelData.title) ?? Apps.entry(modelData.id)
    // Nothing happens in some apps for a click, and not all say so: those built with libappindicator just lack the method.
    property bool still: false

    signal asked

    label: modelData.tooltipTitle || modelData.title || entry?.name || (/^(chrome_status_icon_)?\d+$/.test(modelData.id) ? "App in the background" : modelData.id)
    padding: 6
    onClicked: {
        // With its menu open, any click closes it.
        if (on || modelData.hasMenu && (modelData.onlyMenu || still)) {
            asked();
        } else {
            Desk.close();
            modelData.activate();
        }
    }
    onRightClicked: if (modelData.hasMenu) asked()
    onMiddleClicked: modelData.secondaryActivate()
    onScrolled: delta => modelData.scroll(delta, false)

    TrayImage {
        source: root.modelData.icon
        fallback: Apps.icon(root.entry?.icon ?? "")

        Rectangle {
            visible: root.modelData.status === Status.NeedsAttention
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: -3
            width: 7
            height: 7
            radius: 3.5
            color: Theme.accent
        }
    }

    Process {
        running: root.modelData.hasMenu && !root.modelData.onlyMenu
        command: ["sh", "-c", `
            bus() { busctl --user --timeout=2 "$@"; }
            watcher=org.kde.StatusNotifierWatcher
            for item in $(bus get-property $watcher /StatusNotifierWatcher $watcher RegisteredStatusNotifierItems | cut -d ' ' -f 3- | tr -d '"'); do
                set -- "$1" "\${item%%/*}" "/\${item#*/}" org.kde.StatusNotifierItem
                [ "$(bus get-property "$2" "$3" "$4" Id)" = "s \\"$1\\"" ] || continue
                methods=$(bus introspect "$2" "$3" "$4") || exit 1
                case $methods in *.Activate\\ *) exit 1 ;; *.SecondaryActivate\\ *) exit 0 ;; esac
            done
            exit 1`, "sh", root.modelData.id]
        onExited: code => root.still = code === 0
    }
}
