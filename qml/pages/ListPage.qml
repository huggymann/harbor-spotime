// SPDX-License-Identifier: GPL-3.0-only
// One list: a library section (cmd "library", section playlists/albums/tracks/recent), a
// playlist, album or artist (cmd = kind, uri), or the songs played on this phone (cmd
// "history", onlyComplete = available offline). Songs play in their context from the tapped
// one; albums, playlists and artists open their own page. Songs available offline carry a
// mark; in offline mode only those play.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"
import "../components/Errors.js" as Errors

Page {
    id: page

    property string cmd: "library"
    property string section: ""
    property string uri: ""
    property string title: ""
    property bool onlyComplete: false

    property var header: null
    property var next: null
    property bool busy: false
    property bool itemsHidden: false
    property var error: null
    property int request: -1
    property int saveRequest: -1
    property int pendingRemove: -1
    property int statusRequest: -1
    property int offlineCount: 0
    property int songCount: 0

    readonly property bool offlineOnly: backend.engine.offlineOnly === true || !backend.online
    readonly property bool isHistory: cmd === "history"

    readonly property bool isContext: cmd === "playlist" || cmd === "album" || cmd === "artist"

    ListModel { id: rows }

    function load(offset) {
        if (busy)
            return
        busy = true
        error = null
        var args = { offset: offset }
        if (cmd === "library")
            args.section = section
        else if (cmd === "history")
            args.onlyComplete = onlyComplete
        else
            args.uri = uri
        request = backend.send(cmd, args)
    }

    // Marks the songs available offline (asked once per page of rows).
    function askStatus(from) {
        var uris = []
        for (var i = from; i < rows.count; i++)
            uris.push(rows.get(i).uri)
        if (uris.length)
            statusRequest = backend.send("offlineStatus", { uris: uris })
    }

    function applyStatus(result) {
        var flags = {}
        for (var i = 0; i < result.uris.length; i++)
            flags[result.uris[i]] = result.offline[i] === true
        var songs = 0, offline = 0
        for (var j = 0; j < rows.count; j++) {
            var r = rows.get(j)
            if (flags.hasOwnProperty(r.uri))
                rows.setProperty(j, "offline", flags[r.uri])
            if (r.kind === "track") {
                songs++
                if (rows.get(j).offline)
                    offline++
            }
        }
        songCount = songs
        offlineCount = offline
    }

    function fill(result) {
        if (result.offset === 0)
            rows.clear()
        var from = rows.count
        if (result.header)
            header = result.header
        itemsHidden = result.itemsHidden === true
        next = result.next
        var items = result.items || []
        for (var i = 0; i < items.length; i++) {
            var it = items[i]
            rows.append({ kind: it.kind, uri: it.uri, title: it.title || "",
                          subtitle: it.subtitle || "", image: it.image || "",
                          durationMs: it.durationMs || 0, offline: it.complete === true })
        }
        askStatus(from)
    }

    // Song URIs from `index` on (up to 100); offline: only those available offline.
    function songsFrom(index, offlineOnly) {
        var uris = []
        for (var i = index; i < rows.count && uris.length < 100; i++) {
            var r = rows.get(i)
            if (r.kind === "track" && (!offlineOnly || r.offline))
                uris.push(r.uri)
        }
        return uris
    }

    function formatTime(ms) {
        if (!ms)
            return ""
        var t = Math.round(ms / 1000)
        var m = Math.floor(t / 60), sec = t % 60
        return m + ":" + (sec < 10 ? "0" : "") + sec
    }

    function shuffleAll() {
        backend.send("setShuffle", { enabled: true })
        playAll()
    }

    function showOfflineOnly() {
        //% "Not available offline. Offline mode plays only songs you listened to here."
        Notices.show(qsTrId("spotime-la-not-offline"), Notice.Short, Notice.Bottom)
    }

    function openItem(index) {
        var row = rows.get(index)
        if (row.kind === "track" && (offlineOnly || isHistory)) {
            // Spotime plays the list itself: works without network.
            if (offlineOnly && !row.offline) {
                showOfflineOnly()
                return
            }
            backend.send("playList", { uris: songsFrom(index, offlineOnly), index: 0 })
        } else if (row.kind === "track" || row.kind === "episode") {
            if (cmd === "playlist" || cmd === "album") {
                backend.send("playContext", { context: uri, offset: row.uri })
            } else {
                // Liked or recently played songs: the list itself is the context.
                var from = Math.max(0, index - 20)
                var uris = []
                for (var i = from; i < rows.count && uris.length < 100; i++) {
                    var r = rows.get(i)
                    if (r.kind === "track" || r.kind === "episode")
                        uris.push(r.uri)
                }
                backend.send("playContext", { uris: uris, offset: row.uri })
            }
        } else {
            pageStack.push(Qt.resolvedUrl("ListPage.qml"),
                           { cmd: row.kind, uri: row.uri, title: row.title })
        }
    }

    function playAll() {
        if (offlineOnly || isHistory) {
            var uris = songsFrom(0, offlineOnly)
            if (!uris.length) {
                showOfflineOnly()
                return
            }
            backend.send("playList", { uris: uris, index: 0 })
        } else {
            backend.send("playContext", { context: uri })
        }
    }

    function setLiked(index, saved) {
        var row = rows.get(index)
        if (!saved && cmd === "library" && section === "tracks")
            pendingRemove = index
        saveRequest = backend.send("librarySave", { uri: row.uri, saved: saved })
    }

    Component.onCompleted: load(0)

    Connections {
        target: backend
        onWebResult: {
            if (id === page.request) {
                page.busy = false
                if (ok)
                    page.fill(result)
                else
                    page.error = error
            } else if (id === page.saveRequest) {
                if (ok && page.pendingRemove >= 0 && page.pendingRemove < rows.count
                        && rows.get(page.pendingRemove).uri === result.uri)
                    rows.remove(page.pendingRemove)
                else if (!ok)
                    page.error = error
                page.pendingRemove = -1
            }
        }
        onReply: {
            if (id === page.statusRequest && ok) {
                page.applyStatus(result)
            } else if (id === page.request && ok && result.items !== undefined) {
                // "history" answers at once, not through the Web API.
                page.busy = false
                page.fill(result)
            } else if ((id === page.request || id === page.saveRequest) && !ok) {
                page.busy = false
                page.error = error
            }
        }
    }

    SilicaListView {
        id: list
        anchors.fill: parent
        model: rows

        PullDownMenu {
            MenuItem {
                //% "Play all"
                text: qsTrId("spotime-me-play-all")
                visible: page.isContext || page.isHistory
                onClicked: page.playAll()
            }
            MenuItem {
                //% "Reload"
                text: qsTrId("spotime-me-reload")
                onClicked: page.load(0)
            }
        }

        header: Column {
            width: list.width
            spacing: Theme.paddingMedium

            PageHeader {
                title: page.header && page.header.title ? page.header.title : page.title
                description: page.header ? page.header.subtitle : ""
            }

            Row {
                visible: page.isContext && !!page.header
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                spacing: Theme.paddingLarge
                Image {
                    id: art
                    width: Theme.itemSizeExtraLarge * 1.5
                    height: width
                    fillMode: Image.PreserveAspectCrop
                    sourceSize { width: width; height: height }
                    source: page.header && page.header.image ? page.header.image
                                                              : "image://theme/icon-l-music"
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Theme.paddingMedium
                    Button {
                        //% "Play"
                        text: qsTrId("spotime-bt-play")
                        onClicked: page.playAll()
                    }
                    Button {
                        visible: page.cmd !== "artist" && !page.offlineOnly
                        //% "Shuffle"
                        text: qsTrId("spotime-bt-shuffle")
                        onClicked: page.shuffleAll()
                    }
                }
            }

            Label {
                visible: (page.cmd === "album" || page.cmd === "playlist") && page.songCount > 0
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                text: page.offlineCount === page.songCount
                      //% "All songs available offline"
                      ? qsTrId("spotime-la-all-offline")
                      //% "%1 of %2 songs available offline. Listen to the others to the end on Wi-Fi to add them."
                      : qsTrId("spotime-la-some-offline").arg(page.offlineCount).arg(page.songCount)
            }

            Label {
                visible: page.itemsHidden
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "Spotify shows the songs only of your own playlists. This one still plays: tap Play."
                text: qsTrId("spotime-la-items-hidden")
            }

            SectionHeader {
                visible: page.cmd === "artist" && rows.count > 0
                //% "Albums and singles"
                text: qsTrId("spotime-se-artist-albums")
            }

            Label {
                visible: !!(page.error && page.error.kind)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.errorColor
                text: Errors.text(page.error)
            }
        }

        delegate: SongItem {
            id: item
            contentHeight: Theme.itemSizeMedium
            readonly property bool isSong: model.kind === "track"
            readonly property bool isCurrent: isSong && !!backend.player.track
                                              && backend.player.track.uri === model.uri
            queueUri: isSong ? model.uri : ""
            menu: isSong ? songMenu : null
            onClicked: page.openItem(index)
            opacity: page.offlineOnly && isSong && !model.offline ? 0.4 : 1

            Image {
                id: cover
                x: Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                width: Theme.itemSizeMedium - Theme.paddingSmall
                height: width
                fillMode: Image.PreserveAspectCrop
                sourceSize { width: width; height: height }
                source: model.image || (model.kind === "artist" ? "image://theme/icon-m-media-artists"
                                        : model.kind === "playlist" ? "image://theme/icon-m-media-playlists"
                                        : model.kind === "album" ? "image://theme/icon-m-media-albums"
                                        : "image://theme/icon-m-media-songs")
            }
            Icon {
                id: offlineMark
                visible: item.isSong && model.offline === true
                anchors { right: parent.right; rightMargin: Theme.horizontalPageMargin; verticalCenter: parent.verticalCenter }
                source: "image://theme/icon-s-device-download"
            }
            Column {
                anchors {
                    left: cover.right; leftMargin: Theme.paddingMedium
                    right: offlineMark.visible ? offlineMark.left : parent.right
                    rightMargin: offlineMark.visible ? Theme.paddingSmall : Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }
                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    // The song that plays now stands out.
                    color: item.highlighted || item.isCurrent ? Theme.highlightColor : Theme.primaryColor
                    font.bold: item.isCurrent
                    text: model.title
                }
                Label {
                    width: parent.width
                    visible: text.length > 0
                    truncationMode: TruncationMode.Fade
                    font.pixelSize: Theme.fontSizeSmall
                    color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    text: item.isSong && model.durationMs
                          ? model.subtitle + (model.subtitle ? " · " : "") + page.formatTime(model.durationMs)
                          : model.subtitle
                }
            }

            Component {
                id: songMenu
                ContextMenu {
                    MenuItem {
                        //% "Add to queue"
                        text: qsTrId("spotime-me-add-to-queue")
                        onClicked: backend.send("addToQueue", { uri: model.uri })
                    }
                    MenuItem {
                        visible: !(page.cmd === "library" && page.section === "tracks")
                        //% "Add to Liked Songs"
                        text: qsTrId("spotime-me-like")
                        onClicked: page.setLiked(index, true)
                    }
                    MenuItem {
                        visible: page.cmd === "library" && page.section === "tracks"
                        //% "Remove from Liked Songs"
                        text: qsTrId("spotime-me-unlike")
                        onClicked: page.setLiked(index, false)
                    }
                }
            }
        }

        // Next page when the end comes into view.
        onAtYEndChanged: if (atYEnd && page.next !== null && page.next !== undefined && !page.busy) page.load(page.next)

        footer: Item {
            width: list.width
            height: page.busy && rows.count > 0 ? Theme.itemSizeMedium : Theme.paddingLarge
            BusyIndicator {
                anchors.centerIn: parent
                size: BusyIndicatorSize.Small
                running: page.busy && rows.count > 0
            }
        }

        BusyIndicator {
            anchors.centerIn: parent
            size: BusyIndicatorSize.Large
            running: page.busy && rows.count === 0
        }
        ViewPlaceholder {
            enabled: !page.busy && rows.count === 0 && !page.error && !page.itemsHidden
            text: page.isHistory
                  //% "No songs yet"
                  ? qsTrId("spotime-la-history-empty")
                  //% "Nothing here yet"
                  : qsTrId("spotime-la-list-empty")
            hintText: page.isHistory
                      //% "Songs you listen to to the end on this phone, best on Wi-Fi, appear here and play without internet."
                      ? qsTrId("spotime-la-history-empty-hint")
                      : ""
        }
        VerticalScrollDecorator { }
    }
}
