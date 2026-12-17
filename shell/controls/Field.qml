import QtQuick
import qs.theme

// A text field that grows with what is typed, up to a limit.
Rectangle {
    id: root

    property alias text: edit.text
    property string placeholder
    // What the field is for, when the placeholder doesn't say it.
    property string label: placeholder
    property bool wrong: false
    property int maximumHeight: 180

    // Return, without Shift.
    signal submitted

    function focusInput(): void {
        edit.forceActiveFocus();
    }

    implicitHeight: Math.min(Math.max(edit.implicitHeight + 24, 44), maximumHeight)
    radius: Theme.radiusLarge
    color: Theme.raised
    border.width: 1
    border.color: wrong ? Theme.danger : edit.activeFocus ? Theme.accent : Theme.line

    Flickable {
        id: scroll

        anchors.fill: parent
        anchors.margins: 12
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        contentHeight: edit.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        TextEdit {
            id: edit

            width: scroll.width
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            selectByMouse: true
            color: Theme.text
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            font.family: Theme.sans
            font.pixelSize: Theme.body
            activeFocusOnTab: true

            Accessible.name: root.label
            Keys.onTabPressed: nextItemInFocusChain().forceActiveFocus(Qt.TabFocusReason)
            Keys.onBacktabPressed: nextItemInFocusChain(false).forceActiveFocus(Qt.BacktabFocusReason)
            Keys.onReturnPressed: event => {
                if (event.modifiers & Qt.ShiftModifier)
                    event.accepted = false;
                else
                    root.submitted();
            }
            onCursorRectangleChanged: {
                if (cursorRectangle.y < scroll.contentY)
                    scroll.contentY = cursorRectangle.y;
                else if (cursorRectangle.y + cursorRectangle.height > scroll.contentY + scroll.height)
                    scroll.contentY = cursorRectangle.y + cursorRectangle.height - scroll.height;
            }

            Text {
                visible: !edit.text && !edit.preeditText
                text: root.placeholder
                color: Theme.muted
                font: edit.font
            }
        }
    }
}
