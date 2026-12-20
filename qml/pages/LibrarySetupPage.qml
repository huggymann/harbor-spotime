// SPDX-License-Identifier: GPL-3.0-only
// Library and search: the user's own Client ID (Spotify Developer Dashboard) and a one-time
// sign-in, done on another device through a small page the phone serves on the Wi-Fi.
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components/Errors.js" as Errors

Page {
    id: page

    readonly property var web: backend.web
    readonly property string state_: web.state || "noClientId"
    readonly property string dashboardUrl: "https://developer.spotify.com/dashboard"
    property bool editId: false
    property var requestError: null

    Connections {
        target: backend
        onWebRequestFailed: page.requestError = error
        onWebChanged: {
            if (page.state_ === "ready" && page.status === PageStatus.Active && page.web.user)
                pageStack.pop()
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        PullDownMenu {
            visible: page.state_ === "ready"
            MenuItem {
                //% "Sign out of library"
                text: qsTrId("spotime-me-web-logout")
                onClicked: backend.webLogout()
            }
        }

        Column {
            id: column
            width: parent.width
            spacing: Theme.paddingMedium

            PageHeader {
                //% "Library and search"
                title: qsTrId("spotime-he-library-setup")
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                //% "Your playlists, library and search come from Spotify's Web API. It needs an app of your own in Spotify's developer dashboard (free, a few minutes, once) and a sign-in about twice a year."
                text: qsTrId("spotime-la-library-intro")
            }

            Label {
                readonly property var error: page.requestError || page.web.error
                visible: !!(error && error.kind)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.errorColor
                text: Errors.text(error)
            }

            // ---- 1. Client ID ----
            SectionHeader {
                //% "1. Your app in the developer dashboard"
                text: qsTrId("spotime-se-client-id")
            }
            Column {
                visible: page.state_ === "noClientId" || page.editId
                width: parent.width
                spacing: Theme.paddingMedium

                Label {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.fontSizeSmall
                    color: Theme.secondaryHighlightColor
                    //% "On a computer: open the dashboard below, choose “Create app”, any name (e.g. Spotime), add the redirect URI below, tick “Web API”, save. Then copy the app's Client ID here."
                    text: qsTrId("spotime-la-client-id-steps")
                }
                DetailItem {
                    //% "Dashboard"
                    label: qsTrId("spotime-la-dashboard")
                    value: page.dashboardUrl
                }
                DetailItem {
                    //% "Redirect URI"
                    label: qsTrId("spotime-la-redirect-uri")
                    value: page.web.redirectUri || "http://127.0.0.1:5588/callback"
                }
                TextField {
                    id: idField
                    width: parent.width
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                    //% "Client ID"
                    label: qsTrId("spotime-la-client-id")
                    placeholderText: label
                    text: page.web.clientId || ""
                    EnterKey.enabled: text.trim().length > 0
                    EnterKey.iconSource: "image://theme/icon-m-enter-accept"
                    EnterKey.onClicked: page.saveId()
                }
                Row {
                    anchors.horizontalCenter: parent.horizontalCenter
                    spacing: Theme.paddingLarge
                    Button {
                        //% "Paste"
                        text: qsTrId("spotime-bt-paste")
                        enabled: Clipboard.hasText
                        onClicked: idField.text = Clipboard.text.trim()
                    }
                    Button {
                        //% "Save"
                        text: qsTrId("spotime-bt-save")
                        enabled: idField.text.trim().length > 0
                        onClicked: page.saveId()
                    }
                }
            }
            Label {
                visible: page.state_ !== "noClientId" && !page.editId
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "Client ID saved."
                text: qsTrId("spotime-la-client-id-saved")
            }
            Button {
                visible: page.state_ !== "noClientId" && !page.editId && page.state_ !== "signingIn"
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Change Client ID"
                text: qsTrId("spotime-bt-change-client-id")
                onClicked: page.editId = true
            }

            // ---- 2. sign-in ----
            SectionHeader {
                visible: page.state_ !== "noClientId" && !page.editId
                //% "2. Sign in"
                text: qsTrId("spotime-se-web-sign-in")
            }
            Button {
                visible: page.state_ === "signedOut" && !page.editId
                anchors.horizontalCenter: parent.horizontalCenter
                //% "Start sign-in"
                text: qsTrId("spotime-bt-web-login")
                onClicked: {
                    page.requestError = null
                    backend.webLogin()
                }
            }
            Column {
                visible: page.state_ === "signingIn"
                width: parent.width
                spacing: Theme.paddingMedium

                Label {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    wrapMode: Text.Wrap
                    color: Theme.highlightColor
                    text: page.web.helperUrl
                          //% "On a computer on the same Wi-Fi, open this address in the browser and follow the two steps there:"
                          ? qsTrId("spotime-la-helper-hint")
                          //% "No Wi-Fi address found. Use the steps below."
                          : qsTrId("spotime-la-no-helper")
                }
                Label {
                    visible: !!page.web.helperUrl
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    wrapMode: Text.WrapAnywhere
                    horizontalAlignment: Text.AlignHCenter
                    font.pixelSize: Theme.fontSizeLarge
                    color: Theme.highlightColor
                    text: page.web.helperUrl || ""
                }
                BusyIndicator {
                    anchors.horizontalCenter: parent.horizontalCenter
                    size: BusyIndicatorSize.Medium
                    running: page.state_ === "signingIn"
                }

                ExpandingSection {
                    //% "Other ways"
                    title: qsTrId("spotime-se-other-ways")
                    expanded: !page.web.helperUrl
                    content.sourceComponent: Column {
                        width: parent.width
                        spacing: Theme.paddingMedium

                        Label {
                            x: Theme.horizontalPageMargin
                            width: parent.width - 2 * x
                            wrapMode: Text.Wrap
                            font.pixelSize: Theme.fontSizeSmall
                            color: Theme.secondaryHighlightColor
                            //% "Open the sign-in link in any browser (it may stay blank in the Sailfish browser). At the end the browser shows an error page at 127.0.0.1:5588 — copy that address and paste it below."
                            text: qsTrId("spotime-la-paste-steps")
                        }
                        Row {
                            anchors.horizontalCenter: parent.horizontalCenter
                            spacing: Theme.paddingLarge
                            Button {
                                //% "Copy link"
                                text: qsTrId("spotime-bt-copy-link")
                                onClicked: Clipboard.text = page.web.loginUrl || ""
                            }
                            Button {
                                //% "Open here"
                                text: qsTrId("spotime-bt-open-here")
                                onClicked: Qt.openUrlExternally(page.web.loginUrl)
                            }
                        }
                        TextField {
                            id: pasteField
                            width: parent.width
                            inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                            //% "Address after sign-in"
                            label: qsTrId("spotime-la-paste-address")
                            placeholderText: "http://127.0.0.1:5588/callback?code=…"
                        }
                        Row {
                            anchors.horizontalCenter: parent.horizontalCenter
                            spacing: Theme.paddingLarge
                            Button {
                                //% "Paste"
                                text: qsTrId("spotime-bt-paste")
                                enabled: Clipboard.hasText
                                onClicked: pasteField.text = Clipboard.text
                            }
                            Button {
                                //% "Done"
                                text: qsTrId("spotime-bt-done")
                                enabled: pasteField.text.trim().length > 0
                                onClicked: {
                                    page.requestError = null
                                    backend.webLoginPaste(pasteField.text)
                                }
                            }
                        }
                    }
                }
                Button {
                    anchors.horizontalCenter: parent.horizontalCenter
                    //% "Cancel"
                    text: qsTrId("spotime-bt-cancel")
                    onClicked: backend.webCancel()
                }
            }
            Label {
                visible: page.state_ === "ready"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                text: page.web.user
                      //% "Signed in as %1."
                      ? qsTrId("spotime-la-web-signed-in").arg(page.web.user.name)
                      //% "Signed in. Loading your profile…"
                      : qsTrId("spotime-la-web-loading")
            }
        }
        VerticalScrollDecorator { }
    }

    function saveId() {
        var id = idField.text.trim()
        if (!id.length)
            return
        page.requestError = null
        backend.setClientId(id)
        idField.focus = false
        page.editId = false
    }
}
