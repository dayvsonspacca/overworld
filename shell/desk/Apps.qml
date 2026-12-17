pragma Singleton

import Quickshell
import QtQuick

Singleton {
    readonly property var all: [...DesktopEntries.applications.values].filter(e => !e.noDisplay).sort((a, b) => a.name.localeCompare(b.name))

    function entry(id: string): DesktopEntry {
        // Reading the list makes what calls this follow the apps installed.
        return all.length && id ? DesktopEntries.heuristicLookup(id) : null;
    }

    function icon(name: string): string {
        return Quickshell.iconPath(name || "application-x-executable", true) || Quickshell.iconPath("application-x-executable");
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

    function launch(entry: DesktopEntry): void {
        entry?.execute();
    }
}
