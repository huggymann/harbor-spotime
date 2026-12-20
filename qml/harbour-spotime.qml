// SPDX-License-Identifier: GPL-3.0-only
import QtQuick 2.6
import Sailfish.Silica 1.0
import "pages"
import "components"
import "components/Errors.js" as Errors

ApplicationWindow {
    id: app

    // Filled from the core's "version" reply (About section).
    property var coreInfo: ({})
    property int versionRequest: -1

    // Home once the engine runs and is paired; the setup page otherwise. Pages pushed on top of
    // Home (player) stay while ready.
    function syncPage() {
        if (pageStack.busy)
            return
        if (backend.ready) {
            if (!pageStack.find(function(p) { return p.isHome === true }))
                pageStack.replaceAbove(null, Qt.resolvedUrl("pages/HomePage.qml"))
        } else if (backend.engine.state !== "unknown") {
            var current = pageStack.currentPage
            if (!(current && current.isSetup))
                pageStack.replaceAbove(null, Qt.resolvedUrl("pages/SetupPage.qml"))
        }
    }

    // Room for the mini-player; pages shrink above it.
    bottomMargin: miniPlayer.height

    initialPage: Component { SetupPage { } }
    cover: Qt.resolvedUrl("cover/CoverPage.qml")
    allowedOrientations: defaultAllowedOrientations
    _defaultPageOrientations: defaultAllowedOrientations

    Component.onCompleted: versionRequest = backend.send("version")

    Connections {
        target: backend
        onEngineChanged: app.syncPage()
        onReply: if (id === app.versionRequest && ok) app.coreInfo = result
    }
    Connections {
        target: pageStack
        onBusyChanged: app.syncPage()
    }

    // Playback problems show wherever you are (lists no longer open the player).
    property string lastPlayerError: ""
    Connections {
        target: backend
        onPlayerChanged: {
            var e = backend.player.error
            var key = e && e.kind ? e.kind + ":" + (e.message || "") : ""
            if (key && key !== app.lastPlayerError && Qt.application.active)
                Notices.show(Errors.text(e), Notice.Long, Notice.Bottom)
            app.lastPlayerError = key
        }
    }

    MiniPlayer {
        id: miniPlayer
        // Below the pages, in the strip bottomMargin keeps free: the window's own children are
        // laid out in the area above it and would cover the end of every page.
        parent: app._rotatingItem
        z: 2
        // Not on the player itself, nor during setup; portrait only (in landscape the margin
        // would take width, not height).
        wanted: !!pageStack.currentPage && !pageStack.currentPage.isPlayer
                && !pageStack.currentPage.isSetup && pageStack.currentPage.isPortrait
    }

    MediaControls { }
}
