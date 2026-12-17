import Quickshell
import QtQuick
import qs.controls
import qs.theme

Card {
    id: root

    // Months away from this one.
    property int offset: 0
    readonly property date first: new Date(clock.date.getFullYear(), clock.date.getMonth() + offset, 1)
    readonly property int days: new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate()

    spacing: 4

    SystemClock {
        id: clock

        precision: SystemClock.Hours
    }

    Item {
        width: parent.width
        height: 26

        // The month's name, which goes back to this one from any other.
        Rectangle {
            width: name.width + 16
            height: parent.height
            x: -4
            radius: Theme.radius
            color: today.containsMouse ? Theme.hover : "transparent"
            border.width: activeFocus ? 2 : 0
            border.color: Theme.accent
            activeFocusOnTab: root.offset !== 0

            Accessible.role: root.offset ? Accessible.Button : Accessible.StaticText
            Accessible.name: root.offset ? `${name.text}, back to this month` : name.text
            Keys.onSpacePressed: root.offset = 0
            Keys.onReturnPressed: root.offset = 0

            Label {
                id: name

                anchors.centerIn: parent
                strong: true
                text: Qt.formatDate(root.first, "MMMM yyyy")
            }

            MouseArea {
                id: today

                anchors.fill: parent
                enabled: root.offset !== 0
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.offset = 0
            }
        }

        Row {
            anchors.right: parent.right

            IconButton {
                implicitWidth: 26
                implicitHeight: 26
                grid: 16
                size: 12
                label: "Previous month"
                path: Glyphs.left
                onClicked: root.offset--
            }

            IconButton {
                implicitWidth: 26
                implicitHeight: 26
                grid: 16
                size: 12
                label: "Next month"
                path: Glyphs.right
                onClicked: root.offset++
            }
        }
    }

    Grid {
        columns: 7
        // Room for the longest month, so that what is below stays where it is.
        height: 22 + 6 * 25

        Repeater {
            model: ["S", "M", "T", "W", "T", "F", "S"]

            Label {
                required property string modelData

                width: (root.width - 24) / 7
                height: 22
                horizontalAlignment: Text.AlignHCenter
                text: modelData
                color: Theme.muted
                font.pixelSize: 12
            }
        }

        Repeater {
            model: root.first.getDay() + root.days

            Item {
                required property int index
                readonly property int day: index - root.first.getDay() + 1
                readonly property bool today: root.offset === 0 && day === clock.date.getDate()

                width: (root.width - 24) / 7
                height: 25

                Rectangle {
                    visible: parent.today
                    anchors.centerIn: parent
                    width: 24
                    height: 24
                    radius: 12
                    color: Theme.accent
                }

                Label {
                    anchors.centerIn: parent
                    visible: parent.day > 0
                    strong: parent.today
                    text: parent.day
                    color: parent.today ? Theme.accentText : Theme.text
                    font.features: ({tnum: 1})
                }
            }
        }
    }
}
