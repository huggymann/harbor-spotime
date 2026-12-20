// SPDX-License-Identifier: GPL-3.0-only
// Offline mode and storage, library sign-in, playback engine, log out, about.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

Page {
    id: page

    property var settings: ({})
    property real usedBytes: -1
    property int settingsRequest: -1
    property int usageRequest: -1
    readonly property var engine: backend.engine
    readonly property var web: backend.web

    function gb(mb) { return (mb / 1024) + " GB" }
    function size(bytes) {
        if (bytes < 0)
            return "…"
        if (bytes < 1024 * 1024 * 1024)
            return Math.round(bytes / (1024 * 1024)) + " MB"
        return (bytes / (1024 * 1024 * 1024)).toFixed(1) + " GB"
    }
    function set(args) { settingsRequest = backend.send("setSettings", args) }

    Component.onCompleted: {
        settingsRequest = backend.send("settings")
        usageRequest = backend.send("cacheUsage")
    }

    Connections {
        target: backend
        onReply: if (id === page.settingsRequest && ok) page.settings = result
        onWebResult: if (id === page.usageRequest && ok) page.usedBytes = result.bytes
    }

    RemorsePopup { id: remorse }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column
            width: parent.width

            PageHeader {
                //% "Settings"
                title: qsTrId("spotime-he-settings")
            }

            SectionHeader {
                //% "Offline"
                text: qsTrId("spotime-se-offline")
            }
            TextSwitch {
                //% "Offline mode"
                text: qsTrId("spotime-ts-offline-mode")
                //% "Only songs available offline play, on any network. Nothing is streamed."
                description: qsTrId("spotime-ts-offline-mode-desc")
                automaticCheck: false
                checked: page.settings.offlineMode === true
                onClicked: page.set({ offlineMode: !checked })
            }
            TextSwitch {
                //% "Offline mode on mobile data"
                text: qsTrId("spotime-ts-data-saver")
                //% "Switches offline mode on by itself whenever you are not on Wi-Fi."
                description: qsTrId("spotime-ts-data-saver-desc")
                automaticCheck: false
                checked: page.settings.dataSaver === true
                onClicked: page.set({ dataSaver: !checked })
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryHighlightColor
                //% "A song becomes available offline when you listen to it to the end, best on Wi-Fi. The playback engine keeps it in its storage below; when that is full, the songs played longest ago make room."
                text: qsTrId("spotime-la-offline-how")
            }

            SectionHeader {
                //% "Storage for offline songs"
                text: qsTrId("spotime-se-storage")
            }
            ComboBox {
                id: cacheBox
                //% "Size"
                label: qsTrId("spotime-la-cache-size")
                //% "Changing it restarts the playback engine."
                description: qsTrId("spotime-la-cache-size-desc")
                menu: ContextMenu {
                    Repeater {
                        model: page.settings.cacheSizes || []
                        MenuItem {
                            text: page.gb(modelData)
                            onClicked: page.set({ cacheMb: modelData })
                            // The index can only be set once the item exists.
                            Component.onCompleted: {
                                if (modelData === page.settings.cacheMb)
                                    cacheBox.currentIndex = index
                            }
                        }
                    }
                }
            }
            DetailItem {
                //% "In use"
                label: qsTrId("spotime-la-cache-used")
                value: page.size(page.usedBytes)
            }
            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Clear storage"
                text: qsTrId("spotime-bt-clear-cache")
                onClicked: remorse.execute(
                    //% "Clearing offline songs"
                    qsTrId("spotime-re-clear-cache"), function() {
                        backend.send("clearCache")
                        page.usedBytes = 0
                    })
            }
            Item { width: 1; height: Theme.paddingLarge }
            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Forget played songs"
                text: qsTrId("spotime-bt-forget-history")
                onClicked: remorse.execute(
                    //% "Forgetting played songs"
                    qsTrId("spotime-re-forget-history"), function() { backend.send("forgetHistory") })
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                //% "Spotime remembers which songs you played here (title, artist, a small cover) to list them offline. Forgetting the list keeps the songs in storage."
                text: qsTrId("spotime-la-history-note")
            }

            SectionHeader {
                //% "Library and search"
                text: qsTrId("spotime-he-library-setup")
            }
            NavItem {
                icon: "image://theme/icon-m-media-playlists"
                title: page.web.state === "ready" && page.web.user
                       //% "Signed in as %1"
                       ? qsTrId("spotime-la-web-user").arg(page.web.user.name)
                       //% "Set up library and search"
                       : qsTrId("spotime-la-web-set-up")
                onClicked: pageStack.push(Qt.resolvedUrl("LibrarySetupPage.qml"))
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
                value: qsTrId("spotime-la-days", page.engine.expiresInDays || 0)
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                text: page.engine.updating
                      //% "Downloading a newer engine in the background…"
                      ? qsTrId("spotime-la-engine-updating")
                      //% "Spotify's engine builds stop working 90 days after they are built. Spotime looks for a newer build twice a day and fetches it on Wi-Fi (in the last week also on mobile data, about 13 MB); it is used from the next app start."
                      : qsTrId("spotime-la-engine-auto-update")
            }
            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Update engine"
                text: qsTrId("spotime-bt-update-engine")
                onClicked: backend.installEngine()
            }
            Item { width: 1; height: Theme.paddingLarge }
            Button {
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Log out"
                text: qsTrId("spotime-me-logout")
                onClicked: remorse.execute(
                    //% "Logging out"
                    qsTrId("spotime-re-logout"), function() { backend.logout() })
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                //% "Logging out forgets your Soloist key and this phone's pairing. Songs stay in storage."
                text: qsTrId("spotime-la-logout-note")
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
            Item { width: 1; height: Theme.paddingLarge }
        }
        VerticalScrollDecorator { }
    }
}
