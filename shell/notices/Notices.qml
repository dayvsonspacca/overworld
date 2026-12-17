pragma Singleton

import Quickshell
import Quickshell.Services.Notifications
import Quickshell.Wayland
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
        read();
    }

    // The controls list the notices, so they don't pop up again after them. A critical one still waits for its answer,
    // and one that isn't kept would be lost.
    function read(): void {
        if (Desk.panel === "controls")
            popups = popups.filter(n => critical(n) || n.transient);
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

    function critical(notice: Notification): bool {
        return notice?.urgency === NotificationUrgency.Critical;
    }

    // What a click on the notice does, which apps name "default"; without it, the app's window comes to the front.
    function action(notice: Notification): NotificationAction {
        return notice?.actions.find(a => a.identifier === "default") ?? null;
    }

    function window(notice: Notification): Toplevel {
        const app = Apps.entry(notice?.desktopEntry || notice?.appName || "")?.id;
        return app ? ToplevelManager.toplevels.values.find(t => Apps.entry(t.appId)?.id === app) ?? null : null;
    }

    function open(notice: Notification): void {
        if (action(notice))
            action(notice).invoke();
        else
            window(notice)?.activate();
        Desk.close();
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
            if (!Desk.quiet || root.critical(notice))
                root.late = [...root.late, notice];
            root.show();
        }
    }

    Connections {
        target: Desk

        function onPosingChanged(): void {
            root.show();
        }

        function onPanelChanged(): void {
            root.read();
        }
    }
}
