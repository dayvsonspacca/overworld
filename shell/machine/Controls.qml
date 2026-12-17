import Quickshell
import Quickshell.Bluetooth
import Quickshell.Services.UPower
import QtQuick
import qs.controls
import qs.desk
import qs.lock
import qs.notices
import qs.system
import qs.theme

// The machine's switches and levels, the month, and the notices kept.
Overlay {
    id: root

    property string page
    property bool leaving: false

    readonly property BluetoothAdapter bluetooth: Bluetooth.defaultAdapter
    readonly property var profiles: [PowerProfile.PowerSaver, PowerProfile.Balanced, ...(PowerProfiles.hasPerformanceProfile ? [PowerProfile.Performance] : [])]
    readonly property string profile: ({[PowerProfile.PowerSaver]: "Saver", [PowerProfile.Balanced]: "Balanced", [PowerProfile.Performance]: "Performance"})[PowerProfiles.profile]

    panel: "controls"
    onVisibleChanged: {
        page = "";
        leaving = false;
        month.offset = 0;
    }

    Glass {
        anchors.right: parent.right
        anchors.rightMargin: 8
        y: Theme.barHeight + 8
        width: 336
        height: Math.min(content.implicitHeight + 24, parent.height - y - 8)

        Flickable {
            anchors.fill: parent
            anchors.margins: 12
            contentHeight: content.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: content

                width: parent.width
                spacing: 10

                WifiPage {
                    visible: root.page === "wifi"
                    onBack: root.page = ""
                }

                BluetoothPage {
                    visible: root.page === "bluetooth"
                    onBack: root.page = ""
                }

                Card {
                    visible: root.page === ""

                    Grid {
                        id: grid

                        readonly property real cell: (width - columnSpacing) / 2

                        width: parent.width
                        columns: 2
                        columnSpacing: 10
                        rowSpacing: 12

                        Toggle {
                            width: grid.cell
                            title: "Wi-Fi"
                            detail: Net.network?.name ?? (Net.enabled ? "Not connected" : "Off")
                            path: Net.network ? Net.strength(Net.network) : Glyphs.wifi
                            on: Net.enabled
                            opens: true
                            onClicked: Net.toggle()
                            onOpened: root.page = "wifi"
                        }

                        Toggle {
                            visible: root.bluetooth !== null
                            width: grid.cell
                            title: "Bluetooth"
                            detail: !root.bluetooth?.enabled ? "Off" : root.bluetooth.devices.values.find(d => d.connected)?.name ?? "On"
                            path: Glyphs.bluetooth
                            on: root.bluetooth?.enabled ?? false
                            opens: true
                            onClicked: root.bluetooth.enabled = !root.bluetooth.enabled
                            onOpened: root.page = "bluetooth"
                        }

                        Toggle {
                            width: grid.cell
                            title: "Quiet"
                            detail: Desk.quiet ? "No notices pop up" : "Off"
                            path: Glyphs.bell
                            on: Desk.quiet
                            onClicked: Desk.quiet = !Desk.quiet
                        }

                        Toggle {
                            width: grid.cell
                            title: "Night light"
                            detail: Night.on ? "On" : "Off"
                            path: Glyphs.sun
                            on: Night.on
                            onClicked: Night.on = !Night.on
                        }

                        Toggle {
                            visible: Battery.available
                            width: grid.cell
                            title: root.profile
                            detail: Battery.left
                            path: Battery.glyph
                            on: PowerProfiles.profile !== PowerProfile.Balanced
                            onClicked: PowerProfiles.profile = root.profiles[(root.profiles.indexOf(PowerProfiles.profile) + 1) % root.profiles.length]
                        }
                    }
                }

                Level {
                    visible: root.page === "" && Sound.available
                    title: "Sound"
                    value: Sound.volume
                    onMoved: value => Sound.set(value)
                }

                Level {
                    visible: root.page === "" && Brightness.available
                    title: "Display"
                    value: Brightness.level
                    onMoved: value => Brightness.set(value)
                }

                Media {
                    visible: root.page === "" && player !== null
                }

                Calendar {
                    id: month

                    visible: root.page === ""
                }

                Item {
                    visible: root.page === "" && Notices.all.length > 0
                    width: parent.width
                    height: 24

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 12
                        strong: true
                        text: "Notices"
                    }

                    MouseArea {
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        width: clear.implicitWidth
                        height: parent.height
                        cursorShape: Qt.PointingHandCursor
                        Accessible.role: Accessible.Button
                        Accessible.name: "Clear the notices"
                        onClicked: Notices.clear()

                        Label {
                            id: clear

                            anchors.verticalCenter: parent.verticalCenter
                            text: "Clear"
                            color: Theme.accent
                        }
                    }
                }

                Repeater {
                    model: root.page === "" ? Notices.all : []

                    NoticeCard {
                        required property var modelData

                        width: content.width
                        notice: modelData
                        color: Theme.card
                        onClicked: if (opens) Notices.open(notice)
                        onDismissed: notice.dismiss()
                    }
                }

                Item {
                    width: parent.width
                    height: 32

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 12
                        text: Quickshell.env("USER") ?? ""
                    }

                    Row {
                        anchors.right: parent.right
                        anchors.rightMargin: 4

                        IconButton {
                            grid: 16
                            size: 16
                            label: "Lock"
                            path: Glyphs.lock
                            onClicked: {
                                Desk.close();
                                Locker.lock();
                            }
                        }

                        IconButton {
                            grid: 16
                            size: 16
                            label: "Power"
                            path: Glyphs.power
                            color: root.leaving ? Theme.track : "transparent"
                            onClicked: root.leaving = !root.leaving
                        }
                    }
                }

                Grid {
                    visible: root.leaving
                    width: parent.width
                    columns: 2
                    spacing: 8

                    Repeater {
                        model: [
                            {text: "Sleep", act: () => Session.suspend()},
                            {text: "Log out", act: () => Session.logOut()},
                            {text: "Restart", act: () => Session.restart()},
                            {text: "Shut down", act: () => Session.shutDown()}
                        ]

                        TextButton {
                            required property var modelData

                            width: (content.width - 8) / 2
                            text: modelData.text
                            onClicked: {
                                Desk.close();
                                modelData.act();
                            }
                        }
                    }
                }
            }
        }
    }
}
