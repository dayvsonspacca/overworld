import Quickshell
import Quickshell.Wayland
import QtQuick
import qs.desk

// A panel over the whole screen it was called on; Escape or a click outside its content closes it.
PanelWindow {
    id: root

    required property string panel

    visible: Desk.panel === panel
    screen: Desk.screen
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "overworld:panel"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    anchors {
        top: true
        bottom: true
        left: true
        right: true
    }

    MouseArea {
        anchors.fill: parent
        onClicked: Desk.close()
    }

    Shortcut {
        sequence: "Escape"
        onActivated: Desk.close()
    }
}
