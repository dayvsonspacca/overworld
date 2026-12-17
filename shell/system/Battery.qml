pragma Singleton

import Quickshell
import Quickshell.Services.UPower
import QtQuick
import qs.controls

Singleton {
    readonly property var device: UPower.displayDevice
    readonly property bool available: device?.isLaptopBattery ?? false
    readonly property int percent: Math.round((device?.percentage ?? 0) * 100)
    readonly property bool charging: !UPower.onBattery
    readonly property bool low: available && !charging && percent <= 15
    readonly property string glyph: charging ? Glyphs.charging : Glyphs.battery
    readonly property string left: {
        const seconds = charging ? device?.timeToFull : device?.timeToEmpty;
        if (!seconds)
            return charging ? "Plugged in" : "On battery";
        const minutes = Math.round(seconds / 60);
        const time = minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
        return charging ? `${time} to full` : `${time} left`;
    }
}
