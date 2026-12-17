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
    // What ends the session and has been clicked once, which a second click confirms.
    property string sure

    readonly property BluetoothAdapter bluetooth: Bluetooth.defaultAdapter
    readonly property var profiles: [PowerProfile.PowerSaver, PowerProfile.Balanced, ...(PowerProfiles.hasPerformanceProfile ? [PowerProfile.Performance] : [])]
    readonly property string profile: ({[PowerProfile.PowerSaver]: "Saver", [PowerProfile.Balanced]: "Balanced", [PowerProfile.Performance]: "Performance"})[PowerProfiles.profile]

    panel: "controls"
    onVisibleChanged: {
        page = "";
        leaving = false;
        month.offset = 0;
        // Not on what Tab left it the last time.
        content.forceActiveFocus();
    }
    onLeavingChanged: sure = ""

    Timer {
        id: doubt

        interval: 3000
        onTriggered: root.sure = ""
    }

    // The second half of a double click isn't an answer.
    Timer {
        id: twice

        interval: Application.styleHints.mouseDoubleClickInterval
    }

    Glass {
        anchors.right: parent.right
        anchors.rightMargin: 8
        y: Theme.barHeight + 8
        width: 336
        height: Math.min(content.implicitHeight + foot.height + 34, parent.height - y - 8)

        Scroll {
            x: 12
            y: 12
            width: parent.width - 24
            height: foot.y - y - 10
            contentHeight: content.implicitHeight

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
                            title: "Night light"
                            detail: Night.on ? "On" : "Off"
                            path: Glyphs.moon
                            on: Night.on
                            onClicked: Night.on = !Night.on
                        }

                        // It only asks the system, which the theme follows.
                        Toggle {
                            width: grid.cell
                            title: "Dark"
                            detail: Theme.dark ? "On" : "Off"
                            path: Glyphs.contrast
                            on: Theme.dark
                            onClicked: Quickshell.execDetached(["gsettings", "set", "org.gnome.desktop.interface", "color-scheme", Theme.dark ? "prefer-light" : "prefer-dark"])
                        }

                        Toggle {
                            width: grid.cell
                            title: "Quiet"
                            detail: Desk.quiet ? "On" : "Off"
                            path: Glyphs.bell
                            on: Desk.quiet
                            onClicked: Desk.quiet = !Desk.quiet
                        }

                        Toggle {
                            visible: Battery.available
                            width: grid.cell
                            title: "Power"
                            detail: root.profile
                            path: Battery.glyph
                            on: PowerProfiles.profile === PowerProfile.Performance
                            onClicked: PowerProfiles.profile = root.profiles[(root.profiles.indexOf(PowerProfiles.profile) + 1) % root.profiles.length]
                        }
                    }
                }

                Level {
                    visible: root.page === "" && Sound.available
                    title: "Sound"
                    value: Sound.volume
                    path: Sound.glyph
                    muted: Sound.muted
                    onMoved: value => Sound.set(value)
                    onToggled: Sound.toggleMute()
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
                    height: 26

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 12
                        strong: true
                        text: "Notices"
                    }

                    TextButton {
                        anchors.right: parent.right
                        implicitHeight: 26
                        text: "Clear"
                        Accessible.name: "Clear the notices"
                        onClicked: Notices.clear()
                    }
                }

                Repeater {
                    model: ScriptModel {
                        values: root.page === "" ? Notices.all : []
                    }

                    NoticeCard {
                        required property var modelData

                        width: content.width
                        notice: modelData
                        color: Theme.card
                        onClicked: if (opens) Notices.open(notice)
                        onDismissed: notice.dismiss()
                    }
                }
            }
        }

        // Always in reach, however long the notices are.
        Column {
            id: foot

            x: 12
            y: parent.height - height - 12
            width: parent.width - 24
            spacing: 10

            Item {
                width: parent.width
                height: 32

                Row {
                    anchors.verticalCenter: parent.verticalCenter
                    x: 12
                    spacing: 10

                    Label {
                        text: Quickshell.env("USER") ?? ""
                    }

                    Label {
                        visible: Battery.available
                        text: Battery.left
                        color: Theme.muted
                    }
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
                        rest: root.leaving ? Theme.track : "transparent"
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
                        {text: "Log out", loses: true, act: () => Session.logOut()},
                        {text: "Restart", loses: true, act: () => Session.restart()},
                        {text: "Shut down", loses: true, act: () => Session.shutDown()}
                    ]

                    TextButton {
                        required property var modelData

                        width: (foot.width - 8) / 2
                        danger: root.sure === modelData.text
                        text: danger ? `${modelData.text} now?` : modelData.text
                        onClicked: {
                            // The unsaved work of every app goes with the session.
                            if (modelData.loses && !danger) {
                                root.sure = modelData.text;
                                doubt.restart();
                                twice.restart();
                                return;
                            }
                            if (twice.running)
                                return;
                            Desk.close();
                            modelData.act();
                        }
                    }
                }
            }
        }
    }
}
