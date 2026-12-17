pragma Singleton

import Quickshell
import Quickshell.Io
import QtQuick
import qs.acp

// Every conversation started here. They share one folder of their own, which also tells them from the agent's work in projects.
Singleton {
    id: root

    readonly property string folder: `${Quickshell.env("XDG_DATA_HOME") || `${Quickshell.env("HOME")}/.local/share`}/overworld/chat`

    // Uniji's name for the agent that only reads; see agents/reader.
    readonly property string agent: "overworld-chat"

    // {id, title}, the most recent first; `name` also gives one to those without a title.
    property var list: []
    // Null is a new conversation, which exists once its first message is sent.
    property Chat current: null
    property string problem
    property bool starting: false
    // A first message sent before the agents could be reached.
    property string held

    // A message that couldn't start its conversation, handed back so it isn't lost.
    signal returned(string text)

    // Over every conversation opened: an agent at work, and one that needs an answer.
    readonly property bool working: Object.values(opened).some(c => c.working)
    readonly property bool waiting: Object.values(opened).some(c => c.questions.length > 0)

    property var opened: ({})

    function name(id: string): string {
        return list.find(c => c.id === id)?.title || opened[id]?.opening.trim().replace(/\s+/g, " ") || "New conversation";
    }

    function open(id: string): void {
        problem = "";
        current = chat(id, true);
    }

    function compose(): void {
        problem = "";
        current = null;
    }

    function send(text: string): void {
        if (current) {
            current.send(text);
            return;
        }

        problem = "";
        if (!Acp.ready) {
            held = text;
            return;
        }
        starting = true;
        Acp.call("session/new", {cwd: folder, mcpServers: [], _meta: {"sh.uniji/sessionNew": {agent}}}, (result, error) => {
            starting = false;
            if (error) {
                problem = `The conversation didn't start. ${error.message}`;
                returned(text);
                return;
            }
            current = chat(result.sessionId, false);
            current.send(text);
            refresh();
        });
    }

    function archive(id: string): void {
        Acp.call("session/archive", {sessionId: id}, (result, error) => {
            if (error) {
                problem = `The conversation wasn't archived. ${error.message}`;
                return;
            }
            if (current?.session === id)
                compose();
            const left = Object.assign({}, opened);
            delete left[id];
            opened[id]?.destroy();
            opened = left;
            refresh();
        });
    }

    function refresh(): void {
        Acp.call("session/list", {cwd: folder}, (result, error) => {
            if (result)
                list = result.sessions.map(s => ({id: s.sessionId, title: s.title ?? ""}));
        });
    }

    function chat(id: string, load: bool): Chat {
        if (!opened[id]) {
            opened = Object.assign({}, opened, {[id]: maker.createObject(root, {session: id})});
            if (load)
                opened[id].load();
        }
        return opened[id];
    }

    function begin(): void {
        if (!Acp.ready || maker.status !== Component.Ready || folderMaker.running)
            return;
        refresh();
        for (const chat of Object.values(opened))
            chat.load();
        if (held) {
            const text = held;
            held = "";
            current = null;
            send(text);
        }
    }

    Component {
        id: maker

        Chat {}
    }

    Process {
        id: folderMaker

        running: true
        command: ["mkdir", "-p", root.folder]
        onExited: root.begin()
    }

    Connections {
        target: Acp

        function onReadyChanged(): void {
            root.begin();
        }

        function onUpdated(session: string, update: var): void {
            root.opened[session]?.take(update);
            // The agent names a conversation after its first turn.
            if (update.sessionUpdate === "session_info_update" || (update.sessionUpdate === "state_update" && update.state === "idle"))
                later.restart();
        }

        function onAsked(id: var, method: string, params: var): void {
            const chat = root.opened[params.sessionId];
            if (chat)
                chat.questions = [...chat.questions, {id, method, params}];
        }

        function onWithdrawn(id: var): void {
            for (const chat of Object.values(root.opened))
                chat.withdraw(id);
        }
    }

    Timer {
        id: later

        interval: 300
        onTriggered: root.refresh()
    }
}
