pragma Singleton

import Quickshell
import Quickshell.Services.Notifications
import QtQuick
import qs.desk

// The notices apps send, kept until someone dismisses them.
Singleton {
    id: root

    readonly property var all: [...server.trackedNotifications.values].reverse()
    // Those on the screen right now.
    property var popups: []
    // Those that came while a picture was being taken, to show after it.
    property var late: []
    property var arrivals: ({})

    function show(): void {
        if (Desk.posing || !late.length)
            return;
        popups = [...popups, ...late];
        late = [];
    }

    function hide(notice: Notification): void {
        popups = popups.filter(n => n !== notice);
        if (notice.transient)
            notice.expire();
    }

    function clear(): void {
        for (const notice of all)
            notice.dismiss();
    }

    // What a click on the notice does, which apps name "default".
    function activate(notice: Notification): void {
        const action = notice.actions.find(a => a.identifier === "default");
        if (action)
            action.invoke();
        else
            notice.dismiss();
    }

    function icon(notice: Notification): string {
        const entry = Apps.entry(notice.desktopEntry || notice.appName);
        // notify-send and others give the name of an icon as the notice's picture.
        const named = notice.image.startsWith("image://icon/") ? notice.image.slice(13) : "";
        return !named && notice.image || Apps.icon(named || notice.appIcon || entry?.icon || "dialog-information");
    }

    NotificationServer {
        id: server

        keepOnReload: true
        persistenceSupported: true
        bodySupported: true
        actionsSupported: true
        imageSupported: true

        onNotification: notice => {
            notice.tracked = true;
            root.arrivals[notice.id] = new Date();
            notice.closed.connect(() => {
                root.popups = root.popups.filter(n => n !== notice);
                root.late = root.late.filter(n => n !== notice);
            });
            if (!Desk.quiet || notice.urgency === NotificationUrgency.Critical)
                root.late = [...root.late, notice];
            root.show();
        }
    }

    Connections {
        target: Desk

        function onPosingChanged(): void {
            root.show();
        }
    }
}
