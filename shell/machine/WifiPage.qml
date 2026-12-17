import Quickshell.Networking
import QtQuick
import qs.controls
import qs.system
import qs.theme

Page {
    id: root

    // The network whose password is being typed.
    property var asking: null
    property string problem

    function pick(network: var): void {
        problem = "";
        asking = null;
        if (network.connected)
            network.disconnect();
        else if (network.known || Net.open(network))
            network.connect();
        else
            asking = network;
    }

    title: "Wi-Fi"
    spacing: 4

    Binding {
        target: Net.wifi
        property: "scannerEnabled"
        value: root.visible
        when: Net.wifi !== null
    }

    Label {
        visible: Net.networks.length === 0
        text: Net.enabled ? "Looking for networks" : "Wi-Fi is off"
        color: Theme.muted
        topPadding: 6
        bottomPadding: 6
    }

    Label {
        visible: root.problem !== ""
        width: parent.width
        wrapMode: Text.Wrap
        text: root.problem
        color: Theme.danger
    }

    Flickable {
        width: parent.width
        height: Math.min(contentHeight, 340)
        contentHeight: list.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        Column {
            id: list

            width: parent.width

            Repeater {
                model: Net.networks

                Column {
                    id: item

                    required property var modelData

                    width: parent.width

                    Entry {
                        title: item.modelData.name
                        detail: item.modelData.stateChanging ? "Connecting" : item.modelData.connected ? "Connected" : item.modelData.known ? "Saved" : Net.open(item.modelData) ? "Open" : ""
                        path: Net.strength(item.modelData)
                        onClicked: root.pick(item.modelData)
                    }

                    Connections {
                        target: item.modelData

                        function onConnectionFailed(reason: int): void {
                            root.problem = `Couldn't connect to ${item.modelData.name}. Check the password and try again.`;
                            if (!Net.open(item.modelData))
                                root.asking = item.modelData;
                        }
                    }

                    Rectangle {
                        visible: root.asking === item.modelData
                        onVisibleChanged: if (visible) password.forceActiveFocus()
                        width: parent.width
                        height: 36
                        radius: Theme.radius + 2
                        color: Theme.card
                        border.width: 1
                        border.color: Theme.accent

                        TextInput {
                            id: password

                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            verticalAlignment: TextInput.AlignVCenter
                            echoMode: TextInput.Password
                            clip: true
                            color: Theme.text
                            font.family: Theme.sans
                            font.pixelSize: Theme.small
                            Accessible.name: `Password for ${item.modelData.name}`
                            Keys.onReturnPressed: {
                                root.asking = null;
                                root.problem = "";
                                item.modelData.connectWithPsk(text);
                                text = "";
                            }

                            Label {
                                anchors.verticalCenter: parent.verticalCenter
                                visible: !password.text
                                text: "Password, then Return"
                                color: Theme.muted
                            }
                        }
                    }
                }
            }
        }
    }
}
