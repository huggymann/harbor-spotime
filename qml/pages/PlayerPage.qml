// SPDX-License-Identifier: GPL-3.0-only
// Now playing: play/pause, next/previous, seek, like. With showLink also a field to play a
// pasted song, album or playlist link.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components/Errors.js" as Errors

Page {
    id: page

    property bool showLink: false
    property bool isPlayer: true
    readonly property var upcoming: backend.queue.upcoming || []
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

    // Whether the current song is in Liked Songs.
    readonly property string likeUri: track && track.uri ? track.uri : ""
    property bool liked: false
    property int containsRequest: -1
    property int saveRequest: -1

    onLikeUriChanged: checkLiked()
    function checkLiked() {
        liked = false
        if (likeUri.indexOf("spotify:track:") === 0 && backend.web.state === "ready")
            containsRequest = backend.send("libraryContains", { uris: [likeUri] })
    }

    Component.onCompleted: {
        syncPosition()
        checkLiked()
        if (backend.ready)
            backend.send("queue")
    }

    Connections {
        target: backend
        onPlayerChanged: page.syncPosition()
        onWebResult: {
            if (id === page.containsRequest && ok && result.uris[0] === page.likeUri)
                page.liked = result.saved[0] === true
            else if (id === page.saveRequest && !ok)
                page.checkLiked()
        }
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

        PullDownMenu {
            visible: backend.web.state === "ready"
            MenuItem {
                //% "Play on…"
                text: qsTrId("spotime-me-devices")
                onClicked: pageStack.push(Qt.resolvedUrl("DevicesPage.qml"))
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                title: page.showLink
                       //% "Play a link"
                       ? qsTrId("spotime-he-player-test")
                       //% "Now playing"
                       : qsTrId("spotime-he-now-playing")
            }

            Label {
                visible: page.showLink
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
                visible: page.showLink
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
                visible: page.showLink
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

            Item { width: 1; height: page.showLink ? Theme.paddingLarge : 0 }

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

            Label {
                visible: !!page.track && page.player.active === false
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "Playing on another device."
                text: qsTrId("spotime-la-other-device")
            }
            Button {
                visible: !!page.track && page.player.active === false
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Play on this phone"
                text: qsTrId("spotime-bt-play-here")
                onClicked: backend.send("playHere")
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

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge * 2
                IconButton {
                    icon.source: "image://theme/icon-m-shuffle"
                    highlighted: page.player.shuffle === true
                    enabled: !!page.track
                    onClicked: backend.send("setShuffle", { enabled: page.player.shuffle !== true })
                }
                IconButton {
                    // Liked Songs: needs the library sign-in; only for songs.
                    enabled: backend.web.state === "ready" && page.likeUri.indexOf("spotify:track:") === 0
                    opacity: enabled ? 1 : 0.3
                    icon.source: "image://theme/icon-m-favorite" + (page.liked ? "-selected" : "")
                    onClicked: {
                        page.liked = !page.liked
                        page.saveRequest = backend.send("librarySave", { uri: page.likeUri, saved: page.liked })
                    }
                }
                IconButton {
                    // off → whole album/playlist → this song → off
                    readonly property string mode: page.player.repeat || "off"
                    icon.source: "image://theme/icon-m-repeat" + (mode === "track" ? "-single" : "")
                    highlighted: mode !== "off"
                    enabled: !!page.track
                    onClicked: backend.send("setRepeat", {
                        mode: mode === "off" ? "context" : mode === "context" ? "track" : "off" })
                }
            }

            SectionHeader {
                visible: page.upcoming.length > 0
                //% "Up next"
                text: qsTrId("spotime-se-up-next")
            }
            Repeater {
                model: page.upcoming
                delegate: Item {
                    width: column.width
                    height: Theme.itemSizeSmall
                    Image {
                        id: thumb
                        x: Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.itemSizeSmall - Theme.paddingSmall
                        height: width
                        fillMode: Image.PreserveAspectCrop
                        sourceSize { width: width; height: height }
                        source: modelData.image || "image://theme/icon-m-media-songs"
                    }
                    Column {
                        anchors {
                            left: thumb.right; leftMargin: Theme.paddingMedium
                            right: parent.right; rightMargin: Theme.horizontalPageMargin
                            verticalCenter: parent.verticalCenter
                        }
                        Label {
                            width: parent.width
                            truncationMode: TruncationMode.Fade
                            font.pixelSize: Theme.fontSizeSmall
                            color: modelData.source === "queue" ? Theme.highlightColor : Theme.primaryColor
                            text: modelData.title
                        }
                        Label {
                            width: parent.width
                            truncationMode: TruncationMode.Fade
                            font.pixelSize: Theme.fontSizeExtraSmall
                            color: Theme.secondaryColor
                            text: modelData.source === "queue"
                                  //% "Queued"
                                  ? qsTrId("spotime-la-queued") + " · " + modelData.subtitle
                                  : modelData.subtitle
                        }
                    }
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
