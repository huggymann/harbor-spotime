// SPDX-License-Identifier: GPL-3.0-only
// The app's cover: album art with title and artist; play/pause and next.
import QtQuick 2.6
import Sailfish.Silica 1.0

CoverBackground {
    readonly property var track: backend.player.track || null

    Image {
        id: art
        anchors.fill: parent
        visible: !!(track && track.image)
        fillMode: Image.PreserveAspectCrop
        source: track && track.image ? track.image : ""
        opacity: 0.35
    }

    Column {
        anchors.centerIn: parent
        width: parent.width - 2 * Theme.paddingLarge
        spacing: Theme.paddingSmall
        visible: !!track

        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
            color: Theme.highlightColor
            text: track ? track.name : ""
        }
        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
            font.pixelSize: Theme.fontSizeExtraSmall
            color: Theme.secondaryColor
            text: track ? track.artists : ""
        }
    }

    Column {
        anchors.centerIn: parent
        width: parent.width - 2 * Theme.paddingLarge
        spacing: Theme.paddingMedium
        visible: !track

        Image {
            anchors.horizontalCenter: parent.horizontalCenter
            source: "/usr/share/icons/hicolor/128x128/apps/harbour-spotime.png"
            width: Theme.iconSizeLarge
            height: width
            sourceSize { width: width; height: height }
        }
        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: "Spotime"
        }
        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            font.pixelSize: Theme.fontSizeExtraSmall
            color: Theme.secondaryColor
            text: backend.ready ? ""
                  //% "Not signed in"
                  : qsTrId("spotime-la-cover-signed-out")
        }
    }

    CoverActionList {
        enabled: backend.ready && !!track
        CoverAction {
            iconSource: "image://theme/icon-cover-" + (backend.player.state === "playing" ? "pause" : "play")
            onTriggered: backend.player.state === "playing" ? backend.pause() : backend.resume()
        }
        CoverAction {
            iconSource: "image://theme/icon-cover-next-song"
            onTriggered: backend.next()
        }
    }
}
