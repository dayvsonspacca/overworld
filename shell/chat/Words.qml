import QtQuick
import qs.theme

// Text an agent wrote, to read, select and follow links in.
TextEdit {
    id: root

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
        cursorShape: root.hoveredLink ? Qt.PointingHandCursor : Qt.IBeamCursor
    }
}
