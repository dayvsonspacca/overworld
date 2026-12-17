import QtQuick
import qs.controls
import qs.theme

// What an agent wrote: markdown, with each block of code in a box of its own.
Column {
    id: root

    property string source

    readonly property var parts: split(source)

    spacing: 12

    function split(text: string): var {
        const parts = [];
        let prose = [];
        let code = null;
        const flush = () => {
            const text = prose.join("\n");
            if (text.trim())
                parts.push({code: false, text: safe(text)});
            prose = [];
        };
        const listed = line => /^\s*([-*+]|\d+[.)])\s/.test(line) || /^\s{2,}\S/.test(line);

        for (const line of text.split("\n")) {
            const fence = line.match(/^ {0,3}(`{3,}|~{3,})/);
            if (code && fence && fence[1].startsWith(code.fence) && !line.trim().slice(fence[1].length)) {
                parts.push({code: true, text: code.lines.join("\n")});
                code = null;
            } else if (code) {
                code.lines.push(line);
            } else if (fence) {
                flush();
                code = {fence: fence[1], lines: []};
            } else {
                // Qt leaves no room between paragraphs, so each is a part, while a list stays whole.
                const before = prose.filter(l => l.trim()).pop() ?? "";
                if (/^#/.test(before) || (line.trim() && prose.length && !prose[prose.length - 1].trim() && !(listed(before) && listed(line))))
                    flush();
                prose.push(line.replace(/^#{1,2} /, "### "));
            }
        }
        if (code)
            parts.push({code: true, text: code.lines.join("\n")});
        flush();
        return parts;
    }

    // Qt would fetch the images and render the HTML an agent writes. An invisible joiner keeps both as the text they are.
    function safe(text: string): string {
        return text.replace(/!\[/g, "!⁠[").replace(/<(?=[a-zA-Z\/!?])/g, "<⁠");
    }

    Repeater {
        model: root.parts.length

        Loader {
            id: part

            required property int index
            readonly property var value: root.parts[index] ?? {code: false, text: ""}

            width: root.width
            sourceComponent: value.code ? code : prose

            Component {
                id: prose

                TextEdit {
                    text: part.value.text
                    textFormat: TextEdit.MarkdownText
                    wrapMode: TextEdit.Wrap
                    readOnly: true
                    selectByMouse: true
                    color: Theme.text
                    selectionColor: Theme.accent
                    selectedTextColor: Theme.accentText
                    font.family: Theme.sans
                    font.pixelSize: Theme.body
                    onLinkActivated: link => {
                        if (/^https?:\/\//.test(link))
                            Qt.openUrlExternally(link);
                    }

                    HoverHandler {
                        cursorShape: parent.hoveredLink ? Qt.PointingHandCursor : Qt.IBeamCursor
                    }
                }
            }

            Component {
                id: code

                CodeBox {
                    text: part.value.text
                }
            }
        }
    }
}
