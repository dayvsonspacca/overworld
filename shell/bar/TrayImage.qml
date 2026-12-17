import Quickshell
import QtQuick
import QtQuick.Effects
import qs.theme

// An icon sent by an app. One of a single color is drawn in the text's, so that a white one shows on a light bar too.
Item {
    id: root

    required property string source
    // Shown when the app's icon can't be.
    property string fallback
    property color color: Theme.text

    readonly property var sources: {
        // A name, and perhaps the app's own folder, where Quickshell doesn't find a file by its name alone.
        const named = source.match(/^image:\/\/icon\/(.*?)(?:\?path=(.*))?$/);
        if (!named || Quickshell.iconPath(named[1], true))
            return [source, fallback].filter(source => source);
        return [...(named[2] ? ["svg", "png"].map(type => `file://${named[2]}/${named[1]}.${type}`) : []), fallback];
    }
    property int tried: 0
    // "plain" is of a single color. Empty until it is known, so that no wrong icon flashes by.
    property string kind
    // How light its single color is, from 0 to 1.
    property real level

    function next(): void {
        if (tried < sources.length)
            tried++;
    }

    implicitWidth: 16
    implicitHeight: 16
    onSourcesChanged: tried = 0

    Image {
        id: image

        anchors.fill: parent
        visible: root.kind === "colorful"
        source: root.sources[root.tried] ?? ""
        sourceSize.width: width
        sourceSize.height: height
        fillMode: Image.PreserveAspectFit
        onSourceChanged: eye.requestPaint()
        onStatusChanged: status === Image.Error ? root.next() : eye.requestPaint()
    }

    MultiEffect {
        anchors.fill: parent
        visible: root.kind === "plain"
        source: image
        // Made white first, as the color is multiplied by what is there.
        brightness: 1 - root.level
        colorization: 1
        colorizationColor: root.color
    }

    // Looks at the icon's colors; nothing of it is seen.
    Canvas {
        id: eye

        anchors.fill: parent
        opacity: 0
        renderStrategy: Canvas.Immediate
        onImageLoaded: requestPaint()
        onPaint: {
            const url = image.source;
            if (image.status !== Image.Ready)
                return;
            // A canvas loads its own copy, at once if the icon is already in use elsewhere.
            if (!isImageLoaded(url))
                loadImage(url);
            if (!isImageLoaded(url))
                return;
            const context = getContext("2d");
            context.clearRect(0, 0, width, height);
            context.drawImage(url, 0, 0, width, height);
            const pixels = context.getImageData(0, 0, width, height).data;

            // Quickshell's sign for an icon it doesn't have is black and this purple, in a checker.
            const corner = 4 * (width - 1);
            const missing = pixels[corner] === 217 && pixels[corner + 1] === 0 && pixels[corner + 2] === 216;

            let seen = false;
            let colorful = false;
            let darkest = 255;
            let lightest = 0;
            for (let i = 0; i < pixels.length; i += 4) {
                // The colors of a nearly clear pixel are rounded too far to tell.
                if (pixels[i + 3] < 96)
                    continue;
                const high = Math.max(pixels[i], pixels[i + 1], pixels[i + 2]);
                const low = Math.min(pixels[i], pixels[i + 1], pixels[i + 2]);
                seen = true;
                colorful = colorful || high - low > 40;
                darkest = Math.min(darkest, low);
                lightest = Math.max(lightest, high);
            }
            if (missing || !seen) {
                // Not from here, where a canvas misses a request to paint again.
                Qt.callLater(root.next);
                return;
            }
            root.level = (darkest + lightest) / 510;
            root.kind = colorful || lightest - darkest > 90 ? "colorful" : "plain";
        }
    }
}
