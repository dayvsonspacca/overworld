import Quickshell
import QtQuick
import qs.controls
import qs.theme

// A row of an app's menu, or the line between two groups of them.
Rectangle {
    id: root

    required property QsMenuEntry modelData
    // Leaves room for a tick or an icon, as another row of the menu has one.
    property bool indented: false
    property bool current: false

    readonly property bool lit: current && modelData.enabled && !modelData.isSeparator
    readonly property color ink: lit ? Theme.accentText : modelData.enabled ? Theme.text : Theme.muted
    readonly property bool ticked: modelData.buttonType !== QsMenuButtonType.None && modelData.checkState !== Qt.Unchecked

    signal picked
    signal pointed(bool inside)

    implicitWidth: label.x + label.implicitWidth + (modelData.hasChildren ? 32 : 12)
    height: modelData.isSeparator ? 9 : 32
    radius: Theme.radius
    color: lit ? Theme.accent : "transparent"

    Accessible.role: modelData.isSeparator ? Accessible.Separator : Accessible.MenuItem
    Accessible.name: modelData.text
    Accessible.checkable: modelData.buttonType !== QsMenuButtonType.None
    Accessible.checked: ticked
    Accessible.onPressAction: root.picked()

    Rectangle {
        visible: root.modelData.isSeparator
        anchors.centerIn: parent
        width: parent.width - 20
        height: 1
        color: Theme.line
    }

    Item {
        visible: !root.modelData.isSeparator
        anchors.fill: parent
        opacity: root.modelData.enabled ? 1 : 0.7

        Glyph {
            visible: root.ticked
            anchors.verticalCenter: parent.verticalCenter
            x: 8
            color: root.ink
            path: root.modelData.checkState === Qt.PartiallyChecked ? "M4 8h8" : Glyphs.check
        }

        TrayImage {
            visible: !root.ticked
            anchors.verticalCenter: parent.verticalCenter
            x: 8
            source: root.modelData.icon
            color: root.ink
        }

        Label {
            id: label

            anchors.verticalCenter: parent.verticalCenter
            x: root.indented ? 32 : 10
            width: Math.min(implicitWidth, parent.width - x - (root.modelData.hasChildren ? 30 : 10))
            color: root.ink
            text: root.modelData.text
        }

        Glyph {
            visible: root.modelData.hasChildren
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: 8
            size: 12
            color: root.ink
            path: Glyphs.right
        }
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.picked()
        onContainsMouseChanged: root.pointed(containsMouse)
    }
}
