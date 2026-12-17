import Quickshell
import Quickshell.Bluetooth
import QtQuick
import qs.controls
import qs.theme

Page {
    id: root

    readonly property BluetoothAdapter adapter: Bluetooth.defaultAdapter
    readonly property var devices: [...(adapter?.devices.values ?? [])].filter(d => d.paired || d.deviceName).sort((a, b) => b.connected - a.connected || b.paired - a.paired || a.name.localeCompare(b.name))
    property string problem

    function pick(device: BluetoothDevice): void {
        problem = "";
        if (device.connected)
            device.disconnect();
        else if (device.paired)
            device.connect();
        else
            device.pair();
    }

    title: "Bluetooth"
    path: Glyphs.bluetooth
    on: adapter?.enabled ?? false
    spacing: 4
    onSwitched: adapter.enabled = !adapter.enabled
    onVisibleChanged: problem = ""

    Binding {
        target: root.adapter
        property: "discovering"
        value: root.visible && (root.adapter?.enabled ?? false)
        when: root.adapter !== null
    }

    Label {
        visible: root.devices.length === 0
        text: root.adapter?.enabled ? "Looking for devices" : "Bluetooth is off"
        color: Theme.muted
        topPadding: 6
        bottomPadding: 6
    }

    Scroll {
        width: parent.width
        height: Math.min(contentHeight, 340)
        contentHeight: list.implicitHeight

        Column {
            id: list

            width: parent.width

            Repeater {
                model: ScriptModel {
                    values: root.devices
                }

                Entry {
                    id: item

                    required property BluetoothDevice modelData
                    readonly property bool pairing: modelData.pairing
                    readonly property bool connecting: modelData.state === BluetoothDeviceState.Connecting

                    title: modelData.name
                    detail: pairing ? "Pairing" : connecting ? "Connecting" : modelData.connected ? (modelData.batteryAvailable ? `${Math.round(modelData.battery * 100)}%` : "Connected") : modelData.paired ? "Paired" : ""
                    action: modelData.connected ? "Disconnect" : ""
                    path: Glyphs.bluetooth
                    onClicked: root.pick(modelData)
                    onPairingChanged: if (!pairing && !modelData.paired) root.problem = `Couldn't pair with ${title}. Put it in pairing mode and try again.`
                    onConnectingChanged: if (!connecting && !modelData.connected) root.problem = `Couldn't connect to ${title}. Check that it's on and close by, then try again.`
                }
            }
        }
    }

    // Under the list, whose rows then stay where they are.
    Label {
        visible: root.problem !== ""
        width: parent.width
        wrapMode: Text.Wrap
        text: root.problem
        color: Theme.danger
    }
}
