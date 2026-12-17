import QtQuick
import QtQuick.Layouts
import qs.controls
import qs.theme

// What an agent wrote: markdown, with a place of its own for each block of code and each table.
Column {
    id: root

    property string source

    readonly property var parts: split(source)

    spacing: 12

    function split(text: string): var {
        const parts = [];
        const lines = text.split("\n");
        let prose = [];
        let code = null;
        const flush = () => {
            const text = prose.join("\n");
            if (text.trim())
                parts.push({kind: "prose", text: safe(text)});
            prose = [];
        };
        const listed = line => /^\s*([-*+]|\d+[.)])\s/.test(line) || /^\s{2,}\S/.test(line);

        for (let i = 0; i < lines.length; i++) {
            const line = lines[i];
            const fence = line.match(/^ {0,3}(`{3,}|~{3,})/);
            const heading = line.match(/^ {0,3}(#{1,6})\s+(.+?)(\s+#+)?\s*$/);
            if (code && fence && fence[1].startsWith(code.fence) && !line.trim().slice(fence[1].length)) {
                parts.push({kind: "code", text: code.lines.join("\n")});
                code = null;
            } else if (code) {
                code.lines.push(line);
            } else if (fence) {
                flush();
                code = {fence: fence[1], lines: []};
            } else if (heading) {
                flush();
                parts.push({kind: "heading", large: heading[1].length < 4, text: inline(heading[2])});
            } else if (/^ {0,3}\S.*\|/.test(line) && /^ {0,3}\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(lines[i + 1] ?? "") && cells(line).length === cells(lines[i + 1]).length) {
                flush();
                const head = cells(line);
                const sides = cells(lines[++i]).map(rule => rule.endsWith(":") ? rule.startsWith(":") ? TextEdit.AlignHCenter : TextEdit.AlignRight : TextEdit.AlignLeft);
                const rows = [head];
                while (lines[i + 1]?.trim() && !/^ {0,3}(`{3,}|~{3,})/.test(lines[i + 1])) {
                    const row = cells(lines[++i]);
                    rows.push(head.map((_, at) => row[at] ?? ""));
                }
                parts.push({kind: "table", sides, cells: [].concat(...rows).map(inline)});
            } else {
                // Qt leaves no room between paragraphs, so each is a part, while a list stays whole.
                const before = prose.filter(l => l.trim()).pop() ?? "";
                if (line.trim() && prose.length && !prose[prose.length - 1].trim() && !(listed(before) && listed(line)))
                    flush();
                prose.push(line);
            }
        }
        if (code)
            parts.push({kind: "code", text: code.lines.join("\n")});
        flush();
        return parts;
    }

    function cells(line: string): var {
        return line.replace(/\\\|/g, "\0").trim().replace(/^\||\|$/g, "").split("|").map(cell => cell.trim().replace(/\0/g, "|"));
    }

    // In a heading or a cell, what would start a list or another heading is only text, such as a lone dash.
    function inline(cell: string): string {
        return safe(cell.replace(/^(\d+)([.)])(?=\s|$)/, "$1\\$2").replace(/^(?=([-+*]|#{1,6})(\s|$)|>|-{2,}$)/, "\\"));
    }

    // Qt would fetch the images and render the HTML an agent writes; an invisible joiner keeps both as the text they are.
    // It also draws links in a blue of its own, so each becomes HTML that has the color.
    function safe(text: string): string {
        const code = /``[^]+?``|`[^`]+`/;
        const link = /\[((?:[^\[\]\\]|\\.|\[[^\[\]]*\])+)\]\(((?:\([^\s()]*\)|[^\s()])+)(?:\s+"[^"]*")?\)/;
        // It ends before the punctuation that follows it.
        const address = /(?:https?:[/]{2}|www\.)(?:\([^\s<>()]*\)|[^\s<>()])*(?:\([^\s<>()]*\)|[^\s<>().,:;!?'"*_~\]|\\])/;
        const escaped = text => text.replace(/[^\w\s\/]|_/g, "\\$&");

        return text.replace(/!\[/g, "!⁠[").replace(/<(https?:\/\/[^\s<>]+)>/g, "$1").replace(/<(?=[a-zA-Z\/!?])/g, "<⁠").replace(new RegExp(`${code.source}|${link.source}|${address.source}|@`, "g"), (found, words, target) => {
            if (found[0] === "`")
                return found;
            if (found === "@")
                return "\\@";
            const to = (target ?? found.replace(/^www/, "http://www")).replace(/&/g, "&amp;").replace(/"/g, "%22");
            // The address shown is escaped, or it would be made a link once more.
            const shown = words?.replace(/`+([^`]+)`+/g, (_, code) => `<span style="font-family:${Theme.mono}">${escaped(code)}</span>`).replace(/(https?:\/\/|www\.)\S*/g, escaped) ?? escaped(found);
            return `<a href="${to}" style="color:${Theme.accent}">${shown}</a>`;
        // HTML right at the start of a list would undo it.
        }).replace(/^(\s*(?:[-*+]|\d+[.)])\s+[*_]{0,3})(?=<a )/gm, "$1⁠");
    }

    component Words: TextEdit {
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

    Repeater {
        model: root.parts.length

        Loader {
            id: part

            required property int index
            readonly property var value: root.parts[index] ?? {kind: "prose", text: ""}

            width: root.width
            sourceComponent: ({prose, heading, code, table})[value.kind]

            Component {
                id: prose

                Words {
                    text: part.value.text ?? ""
                }
            }

            Component {
                id: heading

                Words {
                    text: part.value.text ?? ""
                    font.pixelSize: part.value.large ? 18 : Theme.body
                    font.variableAxes: Theme.strong
                }
            }

            Component {
                id: code

                CodeBox {
                    text: part.value.text ?? ""
                }
            }

            Component {
                id: table

                Item {
                    implicitHeight: grid.height

                    GridLayout {
                        id: grid

                        width: Math.min(implicitWidth, parent.width)
                        columns: part.value.sides?.length ?? 1
                        columnSpacing: 0
                        rowSpacing: 0

                        Repeater {
                            model: part.value.cells ?? []

                            Item {
                                id: cell

                                required property string modelData
                                required property int index

                                implicitWidth: Math.ceil(words.implicitWidth) + 20
                                implicitHeight: words.implicitHeight + 12
                                Layout.fillWidth: true
                                Layout.fillHeight: true

                                Words {
                                    id: words

                                    x: 10
                                    y: 6
                                    width: parent.width - 20
                                    text: cell.modelData
                                    horizontalAlignment: part.value.sides?.[cell.index % grid.columns] ?? TextEdit.AlignLeft
                                    font.variableAxes: cell.index < grid.columns ? Theme.strong : {}
                                }

                                Rectangle {
                                    visible: cell.index < part.value.cells.length - grid.columns
                                    anchors.bottom: parent.bottom
                                    width: parent.width
                                    height: 1
                                    color: Theme.line
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
