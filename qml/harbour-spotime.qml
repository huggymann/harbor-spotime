// SPDX-License-Identifier: GPL-3.0-only
import QtQuick 2.6
import Sailfish.Silica 1.0
import "pages"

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
}
