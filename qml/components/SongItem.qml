// SPDX-License-Identifier: GPL-3.0-only
// A list row that, for songs, adds the song to the queue when swiped from right to left.
import QtQuick 2.6
import Sailfish.Silica 1.0

ListItem {
    id: root

    // The song's URI; rows for albums, playlists … leave it empty (no swipe).
    property string queueUri: ""
    readonly property bool swipeEnabled: queueUri.indexOf("spotify:track:") === 0
    readonly property real threshold: Theme.itemSizeLarge
    readonly property bool armed: contentItem.x <= -threshold

    drag.target: swipeEnabled && !menuOpen ? contentItem : null
    drag.axis: Drag.XAxis
    drag.minimumX: -Math.min(width / 2, threshold * 1.5)
    drag.maximumX: 0
    drag.threshold: Theme.startDragDistance

    function finishSwipe() {
        if (armed) {
            backend.send("addToQueue", { uri: queueUri })
            //% "Added to queue"
            Notices.show(qsTrId("spotime-la-added-to-queue"), Notice.Short, Notice.Bottom)
        }
        slideBack.start()
    }
    onReleased: if (contentItem.x < 0) finishSwipe()
    onCanceled: if (contentItem.x < 0) finishSwipe()

    NumberAnimation {
        id: slideBack
        target: root.contentItem
        property: "x"
        to: 0
        duration: 150
        easing.type: Easing.OutQuad
    }

    // Revealed behind the sliding row.
    Item {
        parent: root
        anchors.fill: parent
        z: -1
        visible: root.contentItem.x < 0
        Row {
            anchors { right: parent.right; rightMargin: Theme.horizontalPageMargin; verticalCenter: parent.verticalCenter }
            spacing: Theme.paddingSmall
            Icon {
                anchors.verticalCenter: parent.verticalCenter
                source: "image://theme/icon-m-add"
                highlighted: root.armed
            }
            Label {
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: Theme.fontSizeExtraSmall
                color: root.armed ? Theme.highlightColor : Theme.secondaryColor
                //% "Queue"
                text: qsTrId("spotime-la-queue-short")
            }
        }
    }
}
