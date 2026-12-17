import QtQuick
import Quickshell.Widgets

// The cover of a track. Until it is `ready` it shows nothing, so what lies under it is what stands for a track without one.
ClippingRectangle {
    id: root

    required property string url
    readonly property bool ready: image.status === Image.Ready || (patience.running && image.implicitWidth > 0)

    visible: ready
    color: "transparent"

    Image {
        id: image

        anchors.fill: parent
        // The player picks the address: a file of this machine or a site over TLS, and nothing else.
        source: /^(file|https):\/\//i.test(root.url) ? root.url : ""
        sourceSize: Qt.size(128, 128)
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        mipmap: true
        retainWhileLoading: true
    }

    // The last cover stays while the next one comes, but not for long: it would be the wrong one.
    Timer {
        id: patience

        running: image.status === Image.Loading
        interval: 1500
    }
}
