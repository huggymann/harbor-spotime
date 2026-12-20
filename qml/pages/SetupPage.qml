// SPDX-License-Identifier: GPL-3.0-only
// One-time setup: download Spotify's playback engine, enter the user's own Soloist key,
// pair with a Spotify app on the same Wi-Fi. Also shown when the engine fails or expires.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components/Errors.js" as Errors

Page {
    id: page

    property bool isSetup: true
    readonly property var engine: backend.engine
    readonly property string state_: engine.state || "unknown"
    readonly property bool installed: state_ !== "missing" && state_ !== "downloading"
                                      && state_ !== "unknown"
                                      && !(engine.error && (engine.error.kind === "engineBroken"
                                                            || engine.error.kind === "engineUnsupported"))
    readonly property bool hasKey: !!engine.hasKey
    property bool editKey: false
    readonly property string dashboardUrl: "https://developer.spotify.com/dashboard/soloist"

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        PullDownMenu {
            visible: page.installed
            MenuItem {
                //% "Download engine again"
                text: qsTrId("spotime-me-reinstall")
                onClicked: backend.installEngine()
            }
            MenuItem {
                visible: page.hasKey
                //% "Forget key and sign-in"
                text: qsTrId("spotime-me-forget")
                onClicked: backend.logout()
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                //% "Set up Spotime"
                title: qsTrId("spotime-he-setup")
            }

            BusyLabel {
                running: page.state_ === "unknown"
                //% "Starting…"
                text: qsTrId("spotime-la-starting")
            }

            Label {
                visible: page.state_ !== "unknown"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                //% "Spotime plays music with Spotify Soloist, Spotify's official playback engine. It needs Spotify Premium. Three steps, once."
                text: qsTrId("spotime-la-setup-intro")
            }

            // ---- error ----
            Label {
                visible: !!(page.engine.error && page.engine.error.kind)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.errorColor
                text: Errors.text(page.engine.error)
            }
            Button {
                visible: page.state_ === "failed" && page.installed && page.hasKey
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Try again"
                text: qsTrId("spotime-bt-retry")
                onClicked: backend.startEngine()
            }

            // ---- 1. engine ----
            SectionHeader {
                visible: page.state_ !== "unknown"
                //% "1. Playback engine"
                text: qsTrId("spotime-se-engine")
            }
            Label {
                visible: page.state_ !== "unknown"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                text: page.installed && page.engine.version
                      //% "Installed: version %1, valid for %n more days."
                      ? qsTrId("spotime-la-engine-installed", page.engine.expiresInDays || 0).arg(page.engine.version)
                      //% "Downloaded from Spotify's server (about 14 MB). Spotify does not allow apps to include it."
                      : qsTrId("spotime-la-engine-download")
            }
            ProgressBar {
                visible: page.state_ === "downloading"
                width: parent.width
                minimumValue: 0
                maximumValue: 1
                value: page.engine.progress || 0
                //% "Downloading"
                label: qsTrId("spotime-la-downloading")
            }
            Button {
                visible: !page.installed && page.state_ !== "downloading" && page.state_ !== "unknown"
                         || page.state_ === "expired"
                anchors.horizontalCenter: parent.horizontalCenter
                text: page.state_ === "expired"
                      //% "Update engine"
                      ? qsTrId("spotime-bt-update-engine")
                      //% "Download engine"
                      : qsTrId("spotime-bt-download-engine")
                onClicked: backend.installEngine()
            }

            // ---- 2. key ----
            SectionHeader {
                visible: page.installed
                //% "2. Your Soloist key"
                text: qsTrId("spotime-se-key")
            }
            Label {
                visible: page.installed && (!page.hasKey || page.editKey)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "On a computer, open the address below, sign in with your Spotify Premium account, accept the terms and create a key. Then paste the key here. It is kept in the system keychain and never shared."
                text: qsTrId("spotime-la-key-hint")
            }
            Label {
                visible: page.installed && (!page.hasKey || page.editKey)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.WrapAnywhere
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.highlightColor
                text: page.dashboardUrl
            }
            Button {
                visible: page.installed && (!page.hasKey || page.editKey)
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Copy address"
                text: qsTrId("spotime-bt-copy-address")
                onClicked: Clipboard.text = page.dashboardUrl
            }
            TextField {
                id: keyField
                visible: page.installed && (!page.hasKey || page.editKey)
                width: parent.width
                echoMode: TextInput.Password
                inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhSensitiveData
                //% "Soloist key"
                label: qsTrId("spotime-la-key")
                placeholderText: label
                EnterKey.enabled: text.trim().length > 0
                EnterKey.iconSource: "image://theme/icon-m-enter-accept"
                EnterKey.onClicked: page.saveKey()
            }
            Row {
                visible: page.installed && (!page.hasKey || page.editKey)
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge
                Button {
                    //% "Paste"
                    text: qsTrId("spotime-bt-paste")
                    enabled: Clipboard.hasText
                    onClicked: keyField.text = Clipboard.text
                }
                Button {
                    //% "Save key"
                    text: qsTrId("spotime-bt-save-key")
                    enabled: keyField.text.trim().length > 0
                    onClicked: page.saveKey()
                }
            }
            Label {
                visible: page.installed && page.hasKey && !page.editKey
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "Key saved."
                text: qsTrId("spotime-la-key-saved")
            }
            Button {
                visible: page.installed && page.hasKey && !page.editKey
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Change key"
                text: qsTrId("spotime-bt-change-key")
                onClicked: page.editKey = true
            }

            // ---- 3. pairing ----
            SectionHeader {
                visible: page.installed && page.hasKey
                //% "3. Connect your account"
                text: qsTrId("spotime-se-pair")
            }
            BusyLabel {
                running: page.installed && page.hasKey && page.state_ === "starting"
                //% "Starting the engine…"
                text: qsTrId("spotime-la-engine-starting")
            }
            Label {
                visible: page.state_ === "running" && !page.engine.loggedIn
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                //% "On a computer, tablet or phone on the same Wi-Fi, open the Spotify app, open the list of devices and choose “%1”. This is needed only once."
                text: qsTrId("spotime-la-pair-hint").arg(page.engine.deviceName || "Spotime")
            }
            BusyIndicator {
                anchors.horizontalCenter: parent.horizontalCenter
                size: BusyIndicatorSize.Medium
                running: page.state_ === "running" && !page.engine.loggedIn
                visible: running
            }
        }
        VerticalScrollDecorator { }
    }

    function saveKey() {
        var key = keyField.text.trim()
        if (!key.length)
            return
        backend.setApiKey(key)
        keyField.text = ""
        keyField.focus = false
        page.editKey = false
    }
}
