// SPDX-License-Identifier: GPL-3.0-only
import QtQuick 2.6
import Sailfish.Silica 1.0

CoverBackground {
    Column {
        anchors.centerIn: parent
        width: parent.width - 2 * Theme.paddingLarge
        spacing: Theme.paddingMedium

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
            text: !backend.ready
                  //% "Not signed in"
                  ? qsTrId("spotime-la-cover-signed-out")
                  : backend.player.track
                    ? backend.player.track.name + "\n" + backend.player.track.artists
                    : ""
        }
    }

    CoverActionList {
        enabled: backend.ready && !!backend.player.track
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
