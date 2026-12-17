import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.acp
import qs.controls
import qs.theme

// A place to talk to an agent about anything: `qs ipc call chat toggle` shows and hides it.
FloatingWindow {
    id: root

    readonly property Chat chat: Chats.current
    readonly property bool narrow: width < 640
    property bool listing: false
    readonly property bool sendable: field.text.trim() !== "" && Acp.ready && !Chats.starting

    readonly property Toplevel shown: ToplevelManager.toplevels.values.find(t => t.appId === "org.quickshell" && t.title === title) ?? null
    // Open, but not where the person is: on another workspace, though a second monitor may show it, or under an app that
    // fills the screen.
    readonly property bool away: {
        const place = Hyprland.toplevels.values.find(t => t.wayland === shown)?.workspace;
        return visible && shown && place ? !place.focused || (place.hasFullscreen && !shown.activated) : false;
    }

    function show(): void {
        listing = false;
        field.focusInput();
        if (away) {
            // A window opens where the person is, so it comes here by opening again.
            visible = false;
            Qt.callLater(() => visible = true);
        } else if (visible) {
            shown?.activate();
        } else {
            visible = true;
        }
    }

    function toggle(): void {
        if (visible && !away)
            visible = false;
        else
            show();
    }

    function ask(message: string): void {
        show();
        Chats.compose();
        Chats.send(message);
    }

    function submit(): void {
        if (!sendable)
            return;
        Chats.send(field.text.trim());
        field.text = "";
        view.pinned = true;
    }

    title: "Chat"
    visible: false
    color: Theme.background
    implicitWidth: 960
    implicitHeight: 680
    minimumSize: Qt.size(380, 400)

    // Closed from outside, as with Super+W, it would still count as asked for, and never open again.
    onClosed: visible = false

    onChatChanged: {
        view.pinned = true;
        field.focusInput();
    }

    IpcHandler {
        target: "chat"

        function toggle(): void {
            root.toggle();
        }

        function open(): void {
            root.show();
        }

        // Starts a new conversation with a message, for anything else that wants to hand one over.
        function ask(message: string): void {
            root.ask(message);
        }
    }

    Component {
        id: call

        Call {
            onTaken: {
                Chats.open(chat.session);
                root.show();
            }
        }
    }

    Connections {
        target: Chats

        // Activated also holds under the search or the shade of a picture, where the question is still seen.
        function onAsked(chat: Chat, question: var): void {
            if (!root.visible || !root.shown?.activated || sidebar.covers || Chats.current !== chat)
                call.createObject(root, {chat, question});
        }

        function onReturned(text: string): void {
            if (!field.text)
                field.text = text;
        }
    }

    Shortcut {
        sequence: "Ctrl+N"
        onActivated: Chats.compose()
    }

    Shortcut {
        sequence: "Escape"
        enabled: sidebar.covers
        onActivated: sidebar.closed()
    }

    Sidebar {
        id: sidebar

        covers: root.narrow && root.listing
        visible: !root.narrow || root.listing
        z: 1
        width: root.narrow ? parent.width : 232
        height: parent.height
        onClosed: {
            root.listing = false;
            field.focusInput();
        }
    }

    Item {
        id: main

        // Tab doesn't go under the list.
        enabled: !sidebar.covers
        anchors.left: root.narrow ? parent.left : sidebar.right
        anchors.right: parent.right
        height: parent.height

        Item {
            id: header

            width: parent.width
            height: 52

            DragHandler {
                target: null
                onActiveChanged: if (active) root.startSystemMove()
            }

            IconButton {
                id: menu

                visible: root.narrow
                anchors.verticalCenter: parent.verticalCenter
                x: 10
                label: "Conversations"
                path: "M4 7h16M4 12h16M4 17h16"
                onClicked: root.listing = true
            }

            Text {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.right: close.left
                anchors.leftMargin: root.narrow ? 52 : 24
                anchors.rightMargin: 12
                text: root.chat ? Chats.name(root.chat.session) : ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: Theme.body
                font.variableAxes: Theme.strong
            }

            IconButton {
                id: close

                anchors.verticalCenter: parent.verticalCenter
                anchors.right: parent.right
                anchors.rightMargin: 10
                label: "Close"
                path: "M6 6l12 12M18 6L6 18"
                onClicked: root.visible = false
            }
        }

        ListView {
            id: view

            // Follows the newest words until the person scrolls away from them.
            property bool pinned: true
            readonly property real sidePadding: Math.max(24, (width - 680) / 2)

            function follow(): void {
                if (pinned)
                    positionViewAtEnd();
            }

            anchors.top: header.bottom
            anchors.bottom: foot.top
            anchors.bottomMargin: 8
            width: parent.width
            clip: true
            spacing: 18
            topMargin: 8
            bottomMargin: 12
            boundsBehavior: Flickable.StopAtBounds
            cacheBuffer: 2000
            model: root.chat?.items ?? null

            onMovementEnded: pinned = atYEnd
            onContentHeightChanged: Qt.callLater(follow)
            onHeightChanged: Qt.callLater(follow)
            onCountChanged: Qt.callLater(follow)

            delegate: Message {
                width: view.width
                sidePadding: view.sidePadding
            }

            footer: Column {
                width: view.width
                leftPadding: view.sidePadding
                rightPadding: view.sidePadding
                topPadding: 18
                spacing: 12

                Repeater {
                    model: root.chat?.outbox ?? []

                    Message {
                        required property string modelData

                        width: parent.width - view.sidePadding * 2
                        opacity: 0.6
                        kind: "user"
                        body: modelData
                        title: ""
                        status: ""
                    }
                }

                Row {
                    visible: root.chat?.working ?? false
                    spacing: 10

                    Rectangle {
                        id: pulse

                        anchors.verticalCenter: parent.verticalCenter
                        width: 8
                        height: 8
                        radius: 4
                        color: Theme.accent

                        SequentialAnimation on opacity {
                            running: pulse.visible && root.visible
                            loops: Animation.Infinite
                            NumberAnimation { to: 0.35; duration: 700; easing.type: Easing.InOutSine }
                            NumberAnimation { to: 1; duration: 700; easing.type: Easing.InOutSine }
                        }
                    }

                    Text {
                        text: "Working"
                        color: Theme.muted
                        font.family: Theme.sans
                        font.pixelSize: Theme.body
                    }
                }
            }
        }

        Rectangle {
            visible: !view.atYEnd && !view.pinned
            anchors.horizontalCenter: view.horizontalCenter
            anchors.bottom: view.bottom
            anchors.bottomMargin: 8
            width: 34
            height: 34
            radius: 17
            color: Theme.raised
            border.width: 1
            border.color: Theme.line

            IconButton {
                anchors.centerIn: parent
                radius: 16
                label: "Go to the newest message"
                path: "M12 5v14M6 13l6 6 6-6"
                onClicked: {
                    view.pinned = true;
                    view.follow();
                }
            }
        }

        Text {
            anchors.horizontalCenter: view.horizontalCenter
            anchors.verticalCenter: view.verticalCenter
            visible: !root.chat || (root.chat.loading && view.count === 0)
            width: Math.min(parent.width - 48, 420)
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: root.chat ? "Opening the conversation" : Chats.starting || Chats.held ? "Starting the conversation" : "What's on your mind?"
            color: root.chat || Chats.starting || Chats.held ? Theme.muted : Theme.text
            font.family: Theme.sans
            font.pixelSize: root.chat || Chats.starting || Chats.held ? Theme.body : Theme.title
            font.variableAxes: root.chat || Chats.starting || Chats.held ? {} : Theme.strong
        }

        Column {
            id: foot

            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 20
            width: Math.min(parent.width - 48, 680)
            spacing: 12

            Loader {
                id: asking

                readonly property var question: root.chat?.questions[0] ?? null
                readonly property bool lost: root.chat?.state === "requires_action" && !question

                width: parent.width
                height: item ? Math.min(item.implicitHeight, main.height * 0.6) : 0
                visible: item !== null
                onLostChanged: patience.out = false
                // A new question gets a new card, so no answer carries over.
                onQuestionChanged: {
                    const focused = activeFocus;
                    if (question)
                        setSource("Question.qml", {chat: root.chat, question});
                    else
                        source = "";
                    if (focused)
                        field.focusInput();
                }
            }

            // A question comes a moment after the agent says it waits for one.
            Timer {
                id: patience

                property bool out: false

                interval: 1000
                running: asking.lost
                onTriggered: out = true
            }

            Text {
                width: parent.width
                visible: text !== ""
                text: {
                    if (Acp.unreachable)
                        return "The agents aren't answering. Check that Uniji is installed, then try again.";
                    if (asking.lost && patience.out)
                        return "The agent is waiting for an answer this window can't give.";
                    return root.chat?.problem || Chats.problem;
                }
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.danger
                font.family: Theme.sans
                font.pixelSize: Theme.small + 1
            }

            TextButton {
                visible: Acp.unreachable
                text: "Try again"
                filled: true
                onClicked: Acp.retry()
            }

            Row {
                width: parent.width
                spacing: 8

                Field {
                    id: field

                    width: parent.width - 52
                    placeholder: Acp.ready ? "Ask anything" : "Waiting for the agents"
                    onSubmitted: root.submit()
                }

                IconButton {
                    readonly property bool stops: (root.chat?.busy ?? false) && !field.text.trim()

                    anchors.bottom: parent.bottom
                    implicitWidth: 44
                    implicitHeight: 44
                    radius: Theme.radiusLarge
                    filled: true
                    enabled: stops || root.sendable
                    opacity: enabled ? 1 : 0.5
                    label: stops ? "Stop" : "Send"
                    path: stops ? "M6 6h12v12H6z" : "M12 19V5M6 11l6-6 6 6"
                    onClicked: stops ? root.chat.stop() : root.submit()
                }
            }
        }
    }
}
