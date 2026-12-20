// SPDX-License-Identifier: GPL-3.0-only
// The bar at the bottom of every page while something plays here: cover, title, play/pause.
// Tap opens the player.
import QtQuick 2.6
import Sailfish.Silica 1.0

BackgroundItem {
    id: bar

    readonly property var player: backend.player
    readonly property var track: player.track || null
    readonly property bool playing: player.state === "playing" || player.state === "loading"
    property bool wanted: true
    // Position, counted on between the engine's reports.
    property real position: 0
    property real syncedAt: 0
    function sync() {
        position = player.positionMs || 0
        syncedAt = Date.now()
    }
    Connections {
        target: backend
        onPlayerChanged: bar.sync()
    }
    Timer {
        running: bar.visible && bar.player.state === "playing" && Qt.application.active
        interval: 1000
        repeat: true
        onTriggered: bar.position = (bar.player.positionMs || 0) + (Date.now() - bar.syncedAt)
    }

    visible: wanted && backend.ready && !!track
    height: visible ? Theme.itemSizeLarge : 0
    width: parent.width
    anchors.bottom: parent.bottom

    onClicked: pageStack.push(Qt.resolvedUrl("../pages/PlayerPage.qml"))

    Rectangle {
        anchors.fill: parent
        color: Theme.rgba(Theme.highlightDimmerColor, 0.9)
    }
    // Progress along the top edge.
    Rectangle {
        height: Math.round(Theme.paddingSmall / 2)
        color: Theme.highlightColor
        width: bar.track && bar.track.durationMs > 0
               ? parent.width * Math.min(1, bar.position / bar.track.durationMs) : 0
    }

    Image {
        id: cover
        x: Theme.horizontalPageMargin
        anchors.verticalCenter: parent.verticalCenter
        width: Theme.itemSizeMedium
        height: width
        fillMode: Image.PreserveAspectCrop
        sourceSize { width: width; height: height }
        source: bar.track && bar.track.image ? bar.track.image : "image://theme/icon-m-media-songs"
    }
    Column {
        anchors {
            left: cover.right; leftMargin: Theme.paddingMedium
            right: button.left; rightMargin: Theme.paddingSmall
            verticalCenter: parent.verticalCenter
        }
        Label {
            width: parent.width
            truncationMode: TruncationMode.Fade
            color: bar.highlighted ? Theme.highlightColor : Theme.primaryColor
            text: bar.track ? bar.track.name : ""
        }
        Label {
            width: parent.width
            truncationMode: TruncationMode.Fade
            font.pixelSize: Theme.fontSizeSmall
            color: Theme.secondaryColor
            text: bar.player.active === false
                  //% "Playing on another device"
                  ? qsTrId("spotime-la-other-device-short")
                  : (bar.track ? bar.track.artists : "")
        }
    }
    IconButton {
        id: button
        anchors { right: parent.right; rightMargin: Theme.horizontalPageMargin; verticalCenter: parent.verticalCenter }
        icon.source: "image://theme/icon-m-" + (bar.playing ? "pause" : "play")
        onClicked: bar.playing ? backend.pause() : backend.resume()
    }
}
