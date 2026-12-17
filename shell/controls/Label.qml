import QtQuick
import qs.theme

Text {
    property bool strong: false

    textFormat: Text.PlainText
    elide: Text.ElideRight
    color: Theme.text
    font.family: Theme.sans
    font.pixelSize: Theme.small
    font.variableAxes: strong ? Theme.strong : {}
}
