pragma Singleton

import Quickshell
import Quickshell.Io
import QtQuick

// The apps kept in the Dock, by desktop id, in ~/.config/overworld/dock.json.
Singleton {
    id: root

    readonly property list<string> apps: store.apps

    function toggle(id: string): void {
        store.apps = apps.includes(id) ? apps.filter(a => a !== id) : [...apps, id];
        file.writeAdapter();
    }

    FileView {
        id: file

        path: `${Quickshell.env("XDG_CONFIG_HOME") || `${Quickshell.env("HOME")}/.config`}/overworld/dock.json`
        blockLoading: true
        printErrors: false
        watchChanges: true
        onFileChanged: reload()

        JsonAdapter {
            id: store

            property list<string> apps: ["kitty", "org.gnome.Nautilus"]
        }
    }
}
