// SPDX-License-Identifier: GPL-3.0-only
// Search: songs, albums, artists, playlists (10 per page: Spotify's limit for personal apps).
// A song plays on this phone; albums, playlists and artists open their page.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"
import "../components/Errors.js" as Errors

Page {
    id: page

    property int request: -1
    property string query: ""
    property bool busy: false
    property var error: null
    property int offset: 0
    property bool more: false
    // Results so far per section key, for "More results".
    property var found: ({})
    // One row per result plus a header row per section: {header, kind, uri, title, subtitle, image}.
    ListModel { id: results }

    readonly property var sections: [
        //% "Songs"
        { key: "tracks", title: qsTrId("spotime-se-songs") },
        //% "Albums"
        { key: "albums", title: qsTrId("spotime-se-albums") },
        //% "Playlists"
        { key: "playlists", title: qsTrId("spotime-se-playlists") },
        //% "Artists"
        { key: "artists", title: qsTrId("spotime-se-artists") }
    ]

    function run(q) {
        q = q.trim()
        if (!q.length)
            return
        page.query = q
        page.error = null
        page.busy = true
        page.offset = 0
        page.found = {}
        page.more = false
        results.clear()
        page.request = backend.search(q)
    }

    function loadMore() {
        page.busy = true
        page.error = null
        page.offset += 10
        page.request = backend.search(page.query, page.offset)
    }

    function fill(result) {
        var all = page.found
        var more = false
        for (var k = 0; k < sections.length; k++) {
            var key = sections[k].key
            var got = result[key] ? result[key] : { items: [], total: 0 }
            all[key] = (all[key] || []).concat(got.items || [])
            if (got.total > page.offset + 10)
                more = true
        }
        page.found = all
        page.more = more && page.offset + 10 < 1000
        results.clear()
        for (var s = 0; s < sections.length; s++) {
            var sec = { items: all[sections[s].key] }
            if (!sec.items.length)
                continue
            results.append({ header: sections[s].title, kind: "", uri: "", title: "", subtitle: "", image: "" })
            for (var i = 0; i < sec.items.length; i++) {
                var it = sec.items[i]
                results.append({ header: "", kind: it.kind, uri: it.uri, title: it.title,
                                 subtitle: it.subtitle || "", image: it.image || "" })
            }
        }
    }

    Connections {
        target: backend
        onWebResult: {
            if (id !== page.request)
                return
            page.busy = false
            if (ok)
                page.fill(result)
            else
                page.error = error
        }
        onReply: {
            if (id === page.request && !ok) {
                page.busy = false
                page.error = error
            }
        }
    }

    SilicaListView {
        id: list
        anchors.fill: parent
        model: results

        PullDownMenu {
            MenuItem {
                //% "Play a link"
                text: qsTrId("spotime-he-player-test")
                onClicked: pageStack.push(Qt.resolvedUrl("PlayerPage.qml"), { showLink: true })
            }
        }

        header: Column {
            width: list.width
            PageHeader {
                //% "Search"
                title: qsTrId("spotime-he-search")
            }
            SearchField {
                id: field
                width: parent.width
                //% "Songs, albums, artists, playlists"
                placeholderText: qsTrId("spotime-ph-search")
                inputMethodHints: Qt.ImhNoAutoUppercase
                EnterKey.enabled: text.trim().length > 0
                EnterKey.iconSource: "image://theme/icon-m-search"
                EnterKey.onClicked: {
                    focus = false
                    page.run(text)
                }
                Component.onCompleted: forceActiveFocus()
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

        delegate: Loader {
            width: list.width
            sourceComponent: model.header ? headerRow : itemRow
            property var row: model
        }

        Component {
            id: headerRow
            SectionHeader { text: row.header }
        }
        Component {
            id: itemRow
            SongItem {
                contentHeight: Theme.itemSizeMedium
                queueUri: row.kind === "track" ? row.uri : ""
                menu: row.kind === "track" ? searchSongMenu : null
                Component {
                    id: searchSongMenu
                    ContextMenu {
                        MenuItem {
                            //% "Add to queue"
                            text: qsTrId("spotime-me-add-to-queue")
                            onClicked: backend.send("addToQueue", { uri: row.uri })
                        }
                        MenuItem {
                            visible: backend.web.state === "ready"
                            //% "Add to Liked Songs"
                            text: qsTrId("spotime-me-like")
                            onClicked: backend.send("librarySave", { uri: row.uri, saved: true })
                        }
                    }
                }
                onClicked: {
                    if (row.kind === "track") {
                        backend.play(row.uri)
                    } else {
                        pageStack.push(Qt.resolvedUrl("ListPage.qml"),
                                       { cmd: row.kind, uri: row.uri, title: row.title })
                    }
                }
                Image {
                    id: art
                    x: Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    width: Theme.itemSizeMedium - Theme.paddingSmall
                    height: width
                    fillMode: Image.PreserveAspectCrop
                    sourceSize { width: width; height: height }
                    source: row.image || "image://theme/icon-m-media-songs"
                }
                Column {
                    anchors {
                        left: art.right; leftMargin: Theme.paddingMedium
                        right: parent.right; rightMargin: Theme.horizontalPageMargin
                        verticalCenter: parent.verticalCenter
                    }
                    Label {
                        width: parent.width
                        truncationMode: TruncationMode.Fade
                        color: highlighted ? Theme.highlightColor : Theme.primaryColor
                        text: row.title
                    }
                    Label {
                        width: parent.width
                        visible: text.length > 0
                        truncationMode: TruncationMode.Fade
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.secondaryColor
                        text: row.subtitle
                    }
                }
            }
        }

        footer: Item {
            width: list.width
            height: Theme.itemSizeLarge
            Button {
                anchors.centerIn: parent
                visible: page.more && !page.busy
                //% "More results"
                text: qsTrId("spotime-bt-more-results")
                onClicked: page.loadMore()
            }
            BusyIndicator {
                anchors.centerIn: parent
                size: BusyIndicatorSize.Small
                running: page.busy && results.count > 0
            }
        }

        BusyIndicator {
            anchors.centerIn: parent
            size: BusyIndicatorSize.Large
            running: page.busy && results.count === 0
        }
        ViewPlaceholder {
            enabled: !page.busy && results.count === 0 && page.query.length > 0 && !page.error
            //% "Nothing found"
            text: qsTrId("spotime-la-nothing-found")
        }
        VerticalScrollDecorator { }
    }
}
