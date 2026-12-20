// SPDX-License-Identifier: GPL-3.0-only
// Signed in: what is playing, the Stage 2 player, engine status.
import QtQuick 2.6
import Sailfish.Silica 1.0

Page {
    id: page

    property bool isHome: true
    readonly property var engine: backend.engine
    readonly property var player: backend.player
    readonly property var track: player.track || null
    readonly property int daysLeft: engine.expiresInDays || 0

    RemorsePopup { id: remorse }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        PullDownMenu {
            MenuItem {
                //% "Log out"
                text: qsTrId("spotime-me-logout")
                //% "Logging out"
                onClicked: remorse.execute(qsTrId("spotime-re-logout"), function() { backend.logout() })
            }
            MenuItem {
                //% "Update engine"
                text: qsTrId("spotime-bt-update-engine")
                onClicked: backend.installEngine()
            }
            MenuItem {
                //% "Play a link"
                text: qsTrId("spotime-he-player-test")
                onClicked: pageStack.push(Qt.resolvedUrl("PlayerPage.qml"))
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                title: "Spotime"
                //% "Signed in"
                description: qsTrId("spotime-he-signed-in")
            }

            BackgroundItem {
                width: parent.width
                height: Theme.itemSizeExtraLarge
                onClicked: pageStack.push(Qt.resolvedUrl("PlayerPage.qml"))

                Image {
                    id: cover
                    x: Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    width: Theme.itemSizeLarge
                    height: width
                    fillMode: Image.PreserveAspectCrop
                    sourceSize { width: width; height: height }
                    source: page.track && page.track.image ? page.track.image : "image://theme/icon-l-music"
                }
                Column {
                    anchors {
                        left: cover.right; leftMargin: Theme.paddingLarge
                        right: playButton.left; rightMargin: Theme.paddingSmall
                        verticalCenter: parent.verticalCenter
                    }
                    Label {
                        width: parent.width
                        truncationMode: TruncationMode.Fade
                        color: Theme.highlightColor
                        text: page.track ? page.track.name
                                         //% "Nothing playing"
                                         : qsTrId("spotime-la-nothing-playing")
                    }
                    Label {
                        width: parent.width
                        truncationMode: TruncationMode.Fade
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.secondaryHighlightColor
                        text: page.track ? page.track.artists
                                         //% "Tap to play a link"
                                         : qsTrId("spotime-la-tap-to-play")
                    }
                }
                IconButton {
                    id: playButton
                    anchors { right: parent.right; rightMargin: Theme.horizontalPageMargin; verticalCenter: parent.verticalCenter }
                    visible: !!page.track
                    icon.source: "image://theme/icon-m-" + (page.player.state === "playing" ? "pause" : "play")
                    onClicked: page.player.state === "playing" ? backend.pause() : backend.resume()
                }
            }

            Label {
                visible: page.player.active === false && !!page.track
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                //% "Playing on another device."
                text: qsTrId("spotime-la-other-device")
            }

            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Play a link"
                text: qsTrId("spotime-he-player-test")
                onClicked: pageStack.push(Qt.resolvedUrl("PlayerPage.qml"))
            }

            Label {
                visible: backend.secretsFailed
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.secondaryHighlightColor
                //% "The system keychain could not keep your Soloist key; you will need to enter it at the next start again."
                text: qsTrId("spotime-la-secrets-failed")
            }

            SectionHeader {
                //% "Playback engine"
                text: qsTrId("spotime-se-engine-status")
            }
            DetailItem {
                //% "Version"
                label: qsTrId("spotime-la-engine-version")
                value: page.engine.version || "–"
            }
            DetailItem {
                //% "Valid for"
                label: qsTrId("spotime-la-engine-valid")
                //% "%n days"
                value: qsTrId("spotime-la-days", page.daysLeft)
            }
            Button {
                visible: page.daysLeft <= 14
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Update engine"
                text: qsTrId("spotime-bt-update-engine")
                onClicked: backend.installEngine()
            }

            SectionHeader {
                //% "About"
                text: qsTrId("spotime-se-about")
            }
            DetailItem {
                //% "App version"
                label: qsTrId("spotime-la-app-version")
                value: appVersion + " (core " + (app.coreInfo.core || "…") + ")"
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                //% "Unofficial app. Playback by Spotify Soloist, Spotify's official engine, under Spotify's terms."
                text: qsTrId("spotime-la-about-engine")
            }
        }
        VerticalScrollDecorator { }
    }
}
