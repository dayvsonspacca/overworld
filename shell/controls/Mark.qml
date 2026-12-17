import QtQuick
import QtQuick.Shapes
import qs.theme

// Overworld's mark: the sun behind two hills.
Item {
    id: root

    property real size: 16

    implicitWidth: size
    implicitHeight: size

    Shape {
        width: 16
        height: 16
        scale: root.size / 16
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillColor: Theme.accent
            PathSvg { path: "M7 5.5a3.5 3.5 0 1 1 7 0a3.5 3.5 0 1 1 -7 0z" }
        }

        ShapePath {
            strokeWidth: -1
            fillColor: Theme.dark ? "#d9739a" : "#8a76a6"
            PathSvg { path: "M0 14C2 8 4 6 6 6s5 5 10 5v3z" }
        }

        ShapePath {
            strokeWidth: -1
            fillColor: Theme.dark ? "#fdf1ea" : "#33182f"
            PathSvg { path: "M0 15v-3c3-1 5 0 8-.5S13 8.500 16 9v6z" }
        }
    }
}
