pragma Singleton

import Quickshell
import Quickshell.Io
import Quickshell.Services.Pam
import QtQuick

Singleton {
    id: root

    property bool locked: false
    readonly property bool busy: pam.active
    property string problem
    property string password

    function lock(): void {
        problem = "";
        locked = true;
    }

    function unlock(text: string): void {
        if (busy || !text)
            return;
        problem = "";
        password = text;
        if (!pam.start()) {
            password = "";
            problem = "Couldn't check the password.";
        }
    }

    // A shell that starts again while locked has to lock again.
    onLockedChanged: memory.setText(locked ? "1" : "0")

    FileView {
        id: memory

        path: `${Quickshell.env("XDG_RUNTIME_DIR")}/overworld-locked`
        blockLoading: true
        printErrors: false
        onLoaded: if (text().trim() === "1") root.locked = true
    }

    PamContext {
        id: pam

        config: "login"
        onResponseRequiredChanged: {
            if (!responseRequired)
                return;
            respond(root.password);
            root.password = "";
        }
        onCompleted: result => {
            if (result === PamResult.Success)
                root.locked = false;
            else
                root.problem = result === PamResult.MaxTries ? "Too many tries. Wait a moment." : "That isn't the password.";
        }
        onError: root.problem = "Couldn't check the password."
    }
}
