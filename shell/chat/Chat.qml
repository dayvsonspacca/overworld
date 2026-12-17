import QtQuick
import qs.acp

// One conversation, kept from the updates its agent sends.
QtObject {
    id: root

    required property string session
    property bool loading: false
    property string state: "idle"
    property string problem
    // The first thing the person said, which names the conversation until the agent does.
    property string opening
    // Sent, but not yet in the conversation.
    property list<string> outbox: []
    // What the agent waits for a person to answer, oldest first: {id, method, params}.
    property var questions: []

    readonly property bool working: state === "running" || outbox.length > 0
    readonly property bool busy: working || state === "requires_action"

    // Each item has every role, since a ListModel fixes them with its first one.
    readonly property ListModel items: ListModel {}

    function load(): void {
        loading = true;
        problem = "";
        items.clear();
        questions = [];
        Acp.call("session/resume", {sessionId: session, cwd: Chats.folder, replayFrom: {type: "start"}}, (result, error) => {
            loading = false;
            // The replay may have brought a problem of its own.
            if (error)
                problem = error.message;
        });
    }

    function send(text: string): void {
        problem = "";
        outbox = [...outbox, text];
        if (!opening)
            opening = text;
        Acp.call("session/prompt", {sessionId: session, prompt: [{type: "text", text}]}, (result, error) => {
            const left = [...outbox];
            left.splice(left.indexOf(text), 1);
            outbox = left;
            if (error)
                problem = `That message wasn't sent. ${error.message}`;
        });
    }

    function stop(): void {
        Acp.notify("session/cancel", {sessionId: session});
    }

    // What a question asks, in a line.
    function words(question: var): string {
        return question.method === "session/request_permission" ? `Allow this? ${question.params.title ?? ""}` : question.params.message ?? "";
    }

    function reply(question: var, result: var): void {
        Acp.answer(question.id, result);
        withdraw(question.id);
        // It goes on, though it may take a while to say so.
        if (!questions.length)
            state = "running";
    }

    function withdraw(id: var): void {
        questions = questions.filter(q => q.id !== id);
    }

    function take(update: var): void {
        switch (update.sessionUpdate) {
        case "user_message":
            put("user", update.messageId, update);
            if (!opening)
                opening = plain(update.content ?? []);
            break;
        case "agent_message":
            put("agent", update.messageId, update);
            break;
        case "agent_message_chunk":
            put("agent", update.messageId, {chunk: plain([update.content])});
            break;
        case "tool_call_update":
            put("tool", update.toolCallId, update);
            break;
        case "tool_call_content_chunk":
            put("tool", update.toolCallId, {chunk: plain([update.content])});
            break;
        case "state_update":
            state = update.state;
            if (update.error)
                problem = update.error.message;
            break;
        }
    }

    // Adds an item or changes the one held; what the change leaves out stays as it was.
    function put(kind: string, key: string, change: var): void {
        let at = items.count - 1;
        while (at >= 0 && (items.get(at).key !== key || items.get(at).kind !== kind))
            at--;

        if (at < 0) {
            at = items.count;
            items.append({kind, key, body: "", title: "", status: ""});
        }

        if (change.chunk)
            items.setProperty(at, "body", items.get(at).body + change.chunk);
        if (change.content !== undefined)
            items.setProperty(at, "body", plain(change.content ?? []));
        if (change.title)
            items.setProperty(at, "title", change.title);
        if (change.status)
            items.setProperty(at, "status", change.status);
    }

    // The lines a patch changes, without the headers around them.
    function changed(patch: string): string {
        let inside = false;
        return patch.split("\n").filter(line => {
            if (line.startsWith("diff --git"))
                inside = false;
            else if (line.startsWith("@@"))
                inside = true;
            else
                return inside && line && !line.startsWith("\\");
            return false;
        }).join("\n");
    }

    function plain(blocks: var): string {
        return blocks.map(block => {
            if (block.type === "content")
                return plain([block.content]).replace(/^```\w*\n|\n```$/g, "");
            if (block.type === "diff")
                return changed(block.patch?.text ?? "") || (block.changes ?? []).map(c => c.path).join("\n");
            if (block.type === "resource_link")
                return block.name ?? block.uri;
            return block.text ?? "";
        }).join("");
    }
}
