import QtQuick
import QtQuick.Shapes

// A line icon, its path drawn on a square grid of 24 unless `grid` says otherwise.
Item {
    id: root

    property string path
    property color color
    property real size: 18
    property int grid: 24
    // Filled and heavier, for what has to be found at a glance.
    property bool solid: false

    implicitWidth: size
    implicitHeight: size

    Shape {
        width: root.grid
        height: root.grid
        scale: root.size / root.grid
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: root.color
            strokeWidth: (root.solid ? 2.7 : 1.8) * root.grid / 24
            fillColor: root.solid ? root.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin

            PathSvg {
                path: root.path
            }
        }
    }
}
