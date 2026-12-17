import Quickshell.Bluetooth
import QtQuick
import qs.controls
import qs.theme

Page {
    id: root

    readonly property BluetoothAdapter adapter: Bluetooth.defaultAdapter
    readonly property var devices: [...(adapter?.devices.values ?? [])].filter(d => d.paired || d.deviceName).sort((a, b) => b.connected - a.connected || b.paired - a.paired)

    function pick(device: BluetoothDevice): void {
        if (device.connected)
            device.disconnect();
        else if (device.paired)
            device.connect();
        else
            device.pair();
    }

    title: "Bluetooth"
    spacing: 4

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

    Repeater {
        model: root.devices.slice(0, 9)

        Entry {
            required property BluetoothDevice modelData

            title: modelData.name
            detail: modelData.pairing ? "Pairing" : modelData.connected ? (modelData.batteryAvailable ? `${Math.round(modelData.battery * 100)}%` : "Connected") : modelData.paired ? "Paired" : ""
            path: Glyphs.bluetooth
            onClicked: root.pick(modelData)
        }
    }
}
