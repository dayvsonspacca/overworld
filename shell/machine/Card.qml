import QtQuick
import qs.theme

Rectangle {
    default property alias content: column.data
    property alias spacing: column.spacing

    width: parent?.width ?? 0
    implicitHeight: column.implicitHeight + 24
    radius: 18
    color: Theme.card

    Column {
        id: column

        x: 12
        y: 12
        width: parent.width - 24
        spacing: 10
    }
}
