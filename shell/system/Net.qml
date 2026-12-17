pragma Singleton

import Quickshell
import Quickshell.Networking
import QtQuick
import qs.controls

Singleton {
    readonly property var wired: Networking.devices.values.find(d => d.type === DeviceType.Wired && d.connected) ?? null
    readonly property var wifi: Networking.devices.values.find(d => d.type === DeviceType.Wifi) ?? null
    readonly property bool enabled: Networking.wifiEnabled
    readonly property var network: wifi?.networks.values.find(n => n.connected) ?? null
    readonly property var networks: [...(wifi?.networks.values ?? [])].filter(n => n.name).sort((a, b) => b.connected - a.connected || b.known - a.known || b.signalStrength - a.signalStrength)
    readonly property string glyph: wired ? Glyphs.wired : network ? strength(network) : Glyphs.offline

    function strength(network: var): string {
        return network.signalStrength > 0.66 ? Glyphs.wifi : network.signalStrength > 0.33 ? Glyphs.wifiMid : Glyphs.wifiLow;
    }

    function open(network: var): bool {
        return [WifiSecurityType.Open, WifiSecurityType.Owe].includes(network.security);
    }

    function toggle(): void {
        Networking.wifiEnabled = !Networking.wifiEnabled;
    }
}
