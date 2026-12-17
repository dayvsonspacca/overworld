import QtQuick

// The icon of an app. It asks for one larger than any place it is shown in and scales it down: asked at the size it shows at,
// a theme can answer with the next one smaller, and the Dock also makes its icons grow.
Image {
    property real side: 44

    width: side
    height: side
    sourceSize.width: 128
    sourceSize.height: 128
    fillMode: Image.PreserveAspectFit
    asynchronous: true
    mipmap: true
}
