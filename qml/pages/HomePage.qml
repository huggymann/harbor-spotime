// SPDX-License-Identifier: GPL-3.0-only
// Home: search, your library, offline songs. What plays is in the bar at the bottom.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components"

Page {
    id: page

    property bool isHome: true
    readonly property var engine: backend.engine
    readonly property int daysLeft: engine.expiresInDays || 0
    readonly property var web: backend.web
    readonly property bool webReady: web.state === "ready"
    readonly property bool offlineOnly: engine.offlineOnly === true
    readonly property bool offlineMode: engine.offlineMode === true

    function openList(args) {
        pageStack.push(Qt.resolvedUrl("ListPage.qml"), args)
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        PullDownMenu {
            MenuItem {
                //% "Settings"
                text: qsTrId("spotime-he-settings")
                onClicked: pageStack.push(Qt.resolvedUrl("SettingsPage.qml"))
            }
            MenuItem {
                text: page.offlineMode
                      //% "Leave offline mode"
                      ? qsTrId("spotime-me-offline-off")
                      //% "Offline mode"
                      : qsTrId("spotime-ts-offline-mode")
                onClicked: backend.send("setSettings", { offlineMode: !page.offlineMode })
            }
        }

        Column {
            id: column
            width: parent.width

            PageHeader {
                title: "Spotime"
                description: page.webReady && page.web.user ? page.web.user.name : ""
            }

            // State that changes what plays: no internet, offline mode, engine running out.
            Label {
                visible: page.offlineOnly || !backend.online
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                text: !backend.online
                      //% "No internet: songs available offline play."
                      ? qsTrId("spotime-la-no-internet")
                      : page.offlineMode
                        //% "Offline mode: only songs available offline play. Nothing is streamed."
                        ? qsTrId("spotime-la-offline-mode-on")
                        //% "Mobile data: offline mode is on (see Settings)."
                        : qsTrId("spotime-la-offline-mobile")
            }
            NavItem {
                visible: page.daysLeft <= 7
                icon: "image://theme/icon-m-warning"
                //% "Playback engine runs out in %n days"
                title: qsTrId("spotime-la-engine-runs-out", page.daysLeft)
                //% "Tap to update it from Spotify."
                description: qsTrId("spotime-la-engine-update-hint")
                onClicked: backend.installEngine()
            }

            // Looks like a search field; opens the search page.
            BackgroundItem {
                visible: page.webReady && !page.offlineOnly
                width: parent.width
                height: Theme.itemSizeMedium
                onClicked: pageStack.push(Qt.resolvedUrl("SearchPage.qml"))
                Rectangle {
                    anchors { fill: parent; leftMargin: Theme.horizontalPageMargin; rightMargin: Theme.horizontalPageMargin
                              topMargin: Theme.paddingSmall; bottomMargin: Theme.paddingSmall }
                    radius: Theme.paddingSmall
                    color: Theme.rgba(Theme.highlightBackgroundColor, Theme.highlightBackgroundOpacity / 2)
                    Icon {
                        id: searchIcon
                        x: Theme.paddingMedium
                        anchors.verticalCenter: parent.verticalCenter
                        source: "image://theme/icon-m-search"
                    }
                    Label {
                        anchors { left: searchIcon.right; leftMargin: Theme.paddingMedium; verticalCenter: parent.verticalCenter }
                        color: Theme.secondaryColor
                        //% "Songs, albums, artists, playlists"
                        text: qsTrId("spotime-ph-search")
                    }
                }
            }

            SectionHeader {
                //% "Your library"
                text: qsTrId("spotime-se-your-library")
            }
            Column {
                width: parent.width
                visible: page.webReady
                NavItem {
                    icon: "image://theme/icon-m-favorite"
                    //% "Liked Songs"
                    title: qsTrId("spotime-la-liked-songs")
                    onClicked: page.openList({ cmd: "library", section: "tracks", title: title })
                }
                NavItem {
                    icon: "image://theme/icon-m-media-playlists"
                    //% "Playlists"
                    title: qsTrId("spotime-se-playlists")
                    onClicked: page.openList({ cmd: "library", section: "playlists", title: title })
                }
                NavItem {
                    icon: "image://theme/icon-m-media-albums"
                    //% "Albums"
                    title: qsTrId("spotime-se-albums")
                    onClicked: page.openList({ cmd: "library", section: "albums", title: title })
                }
                NavItem {
                    icon: "image://theme/icon-m-history"
                    //% "Recently played"
                    title: qsTrId("spotime-la-recently-played")
                    onClicked: page.openList({ cmd: "library", section: "recent", title: title })
                }
            }
            NavItem {
                visible: !page.webReady
                icon: "image://theme/icon-m-media-playlists"
                //% "Set up library and search"
                title: qsTrId("spotime-la-web-set-up")
                //% "Your playlists, albums, liked songs and search. Needs a free developer app, once."
                description: qsTrId("spotime-la-web-set-up-desc")
                onClicked: pageStack.push(Qt.resolvedUrl("LibrarySetupPage.qml"))
            }

            SectionHeader {
                //% "Offline"
                text: qsTrId("spotime-se-offline")
            }
            NavItem {
                icon: "image://theme/icon-m-device-download"
                //% "Available offline"
                title: qsTrId("spotime-la-available-offline")
                //% "Songs you listened to to the end on this phone"
                description: qsTrId("spotime-la-available-offline-desc")
                onClicked: page.openList({ cmd: "history", onlyComplete: true, title: title })
            }
            NavItem {
                icon: "image://theme/icon-m-backup"
                //% "Played on this phone"
                title: qsTrId("spotime-la-played-here")
                onClicked: page.openList({ cmd: "history", onlyComplete: false, title: title })
            }

            Label {
                visible: backend.secretsFailed
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "The system keychain could not keep your Soloist key; you will need to enter it at the next start again."
                text: qsTrId("spotime-la-secrets-failed")
            }
        }
        VerticalScrollDecorator { }
    }
}
