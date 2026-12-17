import Quickshell.Io
import QtQuick
import qs.desk

// Tells of a question nobody is looking at with a notice, as any app would, and takes it back once the question is gone.
Process {
    id: root

    required property Chat chat
    required property var question

    // The person picked the notice.
    signal taken

    // A picture of the screen keeps the notices that are on it.
    readonly property bool over: !Desk.posing && !(chat?.questions.some(q => q.id === question.id) ?? false)

    running: true
    command: ["notify-send", "-a", "Chat", "-i", Qt.resolvedUrl("chat.svg").toString().replace("file://", ""), "-A", "default=Open", "--", "The agent needs an answer", chat?.words(question) ?? ""]
    stdout: SplitParser {
        onRead: root.taken()
    }
    // Interrupted, notify-send closes its notice. A shell that loads again would keep one that opens nothing.
    onOverChanged: if (over) signal(2)
    Component.onDestruction: signal(2)
    onExited: destroy()
}
