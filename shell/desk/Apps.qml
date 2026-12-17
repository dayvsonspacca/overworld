pragma Singleton

import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import Qt.labs.folderlistmodel
import QtQuick

Singleton {
    id: root

    readonly property var all: [...DesktopEntries.applications.values].filter(e => !e.noDisplay).sort((a, b) => a.name.localeCompare(b.name))

    // Icons drawn for Overworld, by the name of the icon each one replaces. Another terminal or file manager only needs a line here.
    readonly property var drawn: ({"kitty": "terminal.svg", "org.gnome.Nautilus": "files.svg"})

    // Pictures the person chose for apps, by the same name: ~/.config/overworld/icons/kitty.png. They win over any other.
    readonly property var chosen: {
        const found = {};
        // It is read again when a picture takes the place of another, which leaves the count as it was.
        for (let i = 0; folder.status === FolderListModel.Ready && i < folder.count; i++)
            // Its time is in the address, so that a new picture under the same name is seen.
            found[folder.get(i, "fileName").replace(/\.[^.]+$/, "")] = `${folder.get(i, "fileUrl")}?${folder.get(i, "fileModified").getTime()}`;
        return found;
    }

    FolderListModel {
        id: folder

        nameFilters: ["*.png", "*.svg"]
        showDirs: false
    }

    // Only a folder that exists is watched.
    Process {
        readonly property string path: `${Quickshell.env("XDG_CONFIG_HOME") || `${Quickshell.env("HOME")}/.config`}/overworld/icons`

        running: true
        command: ["mkdir", "-p", path]
        onExited: folder.folder = `file://${path}`
    }

    function entry(id: string): DesktopEntry {
        // Reading the list makes what calls this follow the apps installed.
        if (!all.length || !id)
            return null;
        const found = DesktopEntries.heuristicLookup(id);
        if (found || !id.toLowerCase().endsWith(".exe"))
            return found;
        // Wine names a window after its program, not after the app installed.
        const program = id.slice(0, -4).toLowerCase();
        return all.find(e => [e.id, e.name].some(text => text.toLowerCase().split(/[^a-z0-9]+/).includes(program))) ?? null;
    }

    function icon(name: string): string {
        if (chosen[name])
            return chosen[name];
        if (drawn[name])
            return Qt.resolvedUrl(drawn[name]);
        return (name && Quickshell.iconPath(name, true)) || Qt.resolvedUrl("app.svg");
    }

    // The apps a query names, the closest first.
    function search(query: string): var {
        const words = query.trim().toLowerCase();
        const rank = e => {
            const name = e.name.toLowerCase();
            if (name.startsWith(words))
                return 0;
            if (name.split(/\s+/).some(w => w.startsWith(words)))
                return 1;
            if (name.includes(words))
                return 2;
            return [e.genericName, ...e.keywords].some(k => k?.toLowerCase().startsWith(words)) ? 3 : 4;
        };
        return all.map(e => ({entry: e, rank: rank(e)})).filter(r => r.rank < 4).sort((a, b) => a.rank - b.rank).map(r => r.entry);
    }

    // The apps called that have no window yet, by id. One that never opens any is let go after a while.
    property var starting: []

    function launch(app: DesktopEntry): void {
        if (!app)
            return;
        app.execute();
        if (ToplevelManager.toplevels.values.some(window => entry(window.appId)?.id === app.id))
            return;
        starting = [...starting, app.id];
        patience.restart();
    }

    Timer {
        id: patience

        interval: 8000
        onTriggered: root.starting = []
    }

    Connections {
        target: ToplevelManager.toplevels

        function onObjectInsertedPost(window: Toplevel): void {
            const id = root.entry(window.appId)?.id;
            root.starting = root.starting.filter(other => other !== id);
        }
    }
}
