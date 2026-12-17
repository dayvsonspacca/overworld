import QtQuick

// What doesn't fit, scrolled.
Flickable {
    id: root

    readonly property Item focused: Window.activeFocusItem

    boundsBehavior: Flickable.StopAtBounds
    clip: true

    // The focus also reaches what is out of sight, which then comes into view.
    onFocusedChanged: {
        let parent = focused?.parent;
        while (parent && parent !== contentItem)
            parent = parent.parent;
        if (!parent || focused.height > height)
            return;
        const y = focused.mapToItem(contentItem, 0, 0).y;
        contentY = Math.max(y + focused.height - height, Math.min(y, contentY));
    }
}
