// SPDX-License-Identifier: GPL-3.0-only
// Stage 2: play a song, album or playlist from a link; play/pause, next/previous, seek.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components/Errors.js" as Errors

Page {
    id: page

    readonly property var player: backend.player
    readonly property var track: player.track || null
    readonly property string state_: player.state || "stopped"
    readonly property int durationMs: track ? track.durationMs : 0
    // The core reports the position about once a second; count on between reports.
    property real basePosition: 0
    property real baseTime: 0
    property real position: 0

    function formatTime(ms) {
        var s = Math.max(0, Math.floor(ms / 1000))
        var m = Math.floor(s / 60)
        s = s % 60
        return m + ":" + (s < 10 ? "0" : "") + s
    }

    function syncPosition() {
        basePosition = player.positionMs || 0
        baseTime = Date.now()
        position = basePosition
    }

    Component.onCompleted: syncPosition()

    Connections {
        target: backend
        onPlayerChanged: page.syncPosition()
    }

    Timer {
        running: page.state_ === "playing" && Qt.application.active
        interval: 250
        repeat: true
        onTriggered: {
            var p = page.basePosition + (Date.now() - page.baseTime)
            page.position = page.durationMs > 0 ? Math.min(p, page.durationMs) : p
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                //% "Play a link"
                title: qsTrId("spotime-he-player-test")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.secondaryHighlightColor
                font.pixelSize: Theme.fontSizeSmall
                //% "In Spotify on another device: Share → Copy link of a song, album or playlist, then paste the link here."
                text: qsTrId("spotime-la-player-hint-2")
            }

            TextField {
                id: linkField
                width: parent.width
                //% "Spotify link"
                label: qsTrId("spotime-la-spotify-link")
                placeholderText: "https://open.spotify.com/track/…"
                inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                EnterKey.enabled: text.trim().length > 0
                EnterKey.iconSource: "image://theme/icon-m-enter-accept"
                EnterKey.onClicked: {
                    focus = false
                    backend.play(text)
                }
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge
                Button {
                    //% "Paste"
                    text: qsTrId("spotime-bt-paste")
                    enabled: Clipboard.hasText
                    onClicked: linkField.text = Clipboard.text
                }
                Button {
                    //% "Play"
                    text: qsTrId("spotime-bt-play")
                    enabled: linkField.text.trim().length > 0
                    onClicked: {
                        linkField.focus = false
                        backend.play(linkField.text)
                    }
                }
            }

            Label {
                visible: !!(page.player.error && page.player.error.kind)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                text: Errors.text(page.player.error)
            }

            Item { width: 1; height: Theme.paddingLarge }

            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(parent.width - 2 * Theme.horizontalPageMargin, Theme.itemSizeHuge * 2.5)
                height: width
                visible: !!(page.track && page.track.image)
                fillMode: Image.PreserveAspectCrop
                sourceSize { width: width; height: height }
                source: page.track && page.track.image ? page.track.image : ""
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeLarge
                color: Theme.highlightColor
                text: page.track ? page.track.name
                                 : page.state_ === "loading"
                                   //% "Loading…"
                                   ? qsTrId("spotime-la-loading")
                                   //% "Nothing playing"
                                   : qsTrId("spotime-la-nothing-playing")
            }
            Label {
                visible: !!page.track
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                color: Theme.secondaryHighlightColor
                text: page.track ? [page.track.artists, page.track.album].filter(function(t) { return t }).join(" · ") : ""
            }

            Slider {
                id: slider
                width: parent.width
                enabled: page.durationMs > 0 && page.state_ !== "stopped"
                minimumValue: 0
                maximumValue: Math.max(1, page.durationMs)
                valueText: page.formatTime(value)
                label: page.durationMs > 0 ? page.formatTime(page.durationMs) : ""
                onDownChanged: if (!down) backend.seek(Math.round(value))
                Binding {
                    target: slider
                    property: "value"
                    value: page.position
                    when: !slider.down
                }
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge
                IconButton {
                    icon.source: "image://theme/icon-m-previous"
                    enabled: !!page.track
                    anchors.verticalCenter: parent.verticalCenter
                    onClicked: backend.previous()
                }
                IconButton {
                    icon.source: "image://theme/icon-l-" + (page.state_ === "playing" ? "pause" : "play")
                    enabled: !!page.track
                    onClicked: page.state_ === "playing" ? backend.pause() : backend.resume()
                }
                IconButton {
                    icon.source: "image://theme/icon-m-next"
                    enabled: !!page.track
                    anchors.verticalCenter: parent.verticalCenter
                    onClicked: backend.next()
                }
            }

            BusyIndicator {
                anchors.horizontalCenter: parent.horizontalCenter
                size: BusyIndicatorSize.Medium
                running: page.state_ === "loading"
                visible: running
            }
        }
        VerticalScrollDecorator { }
    }
}
