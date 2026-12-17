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

        Label {
            anchors.verticalCenter: parent.verticalCenter
            x: 4
            strong: true
            text: Qt.formatDate(root.first, "MMMM yyyy")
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
