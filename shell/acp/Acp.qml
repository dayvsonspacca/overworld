pragma Singleton

import Quickshell
import Quickshell.Io
import QtQuick

// The connection to the agents on this machine, over ACP v2. Uniji serves them on a socket. What it adds to ACP stays out of here.
Singleton {
    id: root

    readonly property bool ready: capabilities !== null
    property var capabilities: null
    // Set once the agents have stayed out of reach for a while, so a slow start shows no alarm.
    property bool unreachable: false

    signal updated(string session, var update)
    signal asked(var id, string method, var params)
    signal withdrawn(var id)

    property int calls: 0
    property var waiting: ({})

    // `done` gets the result, or null and the error.
    function call(method: string, params: var, done: var): void {
        if (!socket.connected) {
            done?.(null, {message: "The agents can't be reached."});
            return;
        }
        waiting[++calls] = done;
        send({id: calls, method, params});
    }

    function notify(method: string, params: var): void {
        send({method, params});
    }

    function answer(id: var, result: var): void {
        send({id, result});
    }

    function retry(): void {
        unreachable = false;
        patience.restart();
        Quickshell.execDetached(["sh", "-c", "PATH=\"$HOME/.local/bin:$PATH\" exec uniji daemon >/dev/null 2>&1"]);
    }

    function send(message: var): void {
        if (!socket.connected)
            return;
        socket.write(`${JSON.stringify(Object.assign({jsonrpc: "2.0"}, message))}\n`);
        socket.flush();
    }

    function receive(line: string): void {
        let message;
        try {
            message = JSON.parse(line);
        } catch (problem) {
            console.warn(`acp: skipped a line that isn't JSON: ${problem.message}`);
            return;
        }

        if (!message.method) {
            const done = waiting[message.id];
            delete waiting[message.id];
            done?.(message.result ?? null, message.error);
        } else if (message.method === "session/update") {
            updated(message.params.sessionId, message.params.update);
        } else if (message.method === "$/cancel_request") {
            withdrawn(message.params.requestId);
        } else if (message.id !== undefined) {
            if (["session/request_permission", "elicitation/create"].includes(message.method)) {
                // A signal sorts the names in an object, but not those in a list.
                const form = message.params.requestedSchema;
                if (form)
                    form.order = Object.keys(form.properties ?? {});
                asked(message.id, message.method, message.params);
            } else {
                send({id: message.id, error: {code: -32601, message: `${message.method} is not supported`}});
            }
        }
    }

    function greet(): void {
        call("initialize", {
            protocolVersion: 2,
            info: {name: "overworld", title: "Overworld", version: "0.1.0"},
            capabilities: {elicitation: {form: {}}}
        }, (result, error) => {
            if (error) {
                console.error(`acp: ${error.message}`);
                unreachable = true;
                return;
            }
            patience.stop();
            unreachable = false;
            capabilities = result.capabilities ?? {};
        });
    }

    Socket {
        id: socket

        path: Quickshell.env("UNIJI_SOCKET") || `${Quickshell.env("HOME")}/.uniji/uniji.sock`
        connected: true

        onConnectedChanged: {
            if (connected) {
                root.greet();
                return;
            }
            root.capabilities = null;
            const dropped = root.waiting;
            root.waiting = {};
            for (const done of Object.values(dropped))
                done?.(null, {message: "The connection to the agents was lost."});
            patience.restart();
        }

        parser: SplitParser {
            onRead: line => root.receive(line)
        }
    }

    Timer {
        interval: 700
        running: !socket.connected
        repeat: true
        onTriggered: socket.connected = true
    }

    Timer {
        id: patience

        interval: 8000
        running: true
        onTriggered: root.unreachable = !root.ready
    }

    // Nothing answers yet a moment after the start: the daemon isn't running.
    Timer {
        interval: 1000
        running: true
        onTriggered: if (!socket.connected) root.retry()
    }
}
