import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.theme

Scope {
    IpcHandler {
        target: "lock"

        function lock(): void {
            Locker.lock();
        }
    }

    WlSessionLock {
        locked: Locker.locked

        WlSessionLockSurface {
            id: surface

            color: Theme.hills[5]

            Hills {
                anchors.fill: parent
            }

            SystemClock {
                id: clock

                precision: SystemClock.Minutes
            }

            Column {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height * 0.14

                Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Qt.formatDate(clock.date, "dddd, MMMM d")
                    strong: true
                    font.pixelSize: 20
                }

                Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Qt.formatTime(clock.date, "h:mm AP").split(" ")[0]
                    strong: true
                    font.pixelSize: 104
                    font.features: ({tnum: 1})
                }
            }

            Column {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: parent.height * 0.12
                spacing: 12

                Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Quickshell.env("USER") ?? ""
                    strong: true
                    color: "#fdf1ea"
                    font.pixelSize: Theme.body
                }

                Glass {
                    width: 260
                    height: 42
                    radius: 21
                    border.color: field.activeFocus ? Theme.accent : Theme.edge

                    TextInput {
                        id: field

                        anchors.fill: parent
                        anchors.leftMargin: 18
                        anchors.rightMargin: 18
                        verticalAlignment: TextInput.AlignVCenter
                        echoMode: TextInput.Password
                        focus: true
                        clip: true
                        readOnly: Locker.busy
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: Theme.body
                        Accessible.name: "Password"
                        Component.onCompleted: forceActiveFocus()
                        Keys.onEscapePressed: text = ""
                        onAccepted: {
                            Locker.unlock(text);
                            text = "";
                        }

                        Label {
                            anchors.verticalCenter: parent.verticalCenter
                            visible: !field.text
                            text: Locker.busy ? "Checking" : "Password"
                            color: Theme.muted
                            font.pixelSize: Theme.body
                        }
                    }
                }

                Label {
                    anchors.horizontalCenter: parent.horizontalCenter
                    // Holds its line, so the field doesn't move.
                    text: Locker.problem || " "
                    color: "#ffb9b0"
                }
            }
        }
    }
}
