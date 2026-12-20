// SPDX-License-Identifier: GPL-3.0-only
// Spotify Connect: your devices; tap one to move playback there (or back to this phone).
import QtQuick 2.6
import Sailfish.Silica 1.0
import "../components/Errors.js" as Errors

Page {
    id: page

    property int request: -1
    property int transferRequest: -1
    property bool busy: false
    property var error: null
    readonly property string thisDevice: backend.engine.deviceName || "Spotime"

    ListModel { id: devices }

    function load() {
        busy = true
        error = null
        request = backend.send("devices")
    }

    function iconFor(type) {
        switch (type) {
        case "Computer": return "image://theme/icon-m-computer"
        case "Smartphone": return "image://theme/icon-m-phone"
        case "Speaker":
        case "AVR":
        case "AudioDongle": return "image://theme/icon-m-speaker"
        default: return "image://theme/icon-m-media-songs"
        }
    }

    function choose(index) {
        var d = devices.get(index)
        if (d.isThis) {
            backend.send("playHere")
        } else {
            transferRequest = backend.send("transfer", { device: d.id })
        }
        //% "Playback moves to %1"
        Notices.show(qsTrId("spotime-la-moving-to").arg(d.isThis ? qsTrId("spotime-la-this-phone") : d.name),
                     Notice.Short, Notice.Bottom)
        reload.restart()
    }

    // Spotify needs a moment before the device list shows the change.
    Timer { id: reload; interval: 2500; onTriggered: page.load() }

    Component.onCompleted: load()

    Connections {
        target: backend
        onWebResult: {
            if (id === page.request) {
                page.busy = false
                if (!ok) {
                    page.error = error
                    return
                }
                devices.clear()
                var list = result.devices || []
                var hasThis = false
                for (var i = 0; i < list.length; i++) {
                    var isThis = list[i].name === page.thisDevice
                    hasThis = hasThis || isThis
                    devices.append({ id: list[i].id, name: list[i].name, type: list[i].type,
                                     active: list[i].active, isThis: isThis })
                }
                // This phone is always offered, even before Spotify lists it.
                if (!hasThis)
                    devices.insert(0, { id: "", name: page.thisDevice, type: "Smartphone",
                                        active: false, isThis: true })
            } else if (id === page.transferRequest && !ok) {
                page.error = error
            }
        }
        onReply: if ((id === page.request || id === page.transferRequest) && !ok) {
            page.busy = false
            page.error = error
        }
    }

    SilicaListView {
        id: list
        anchors.fill: parent
        model: devices

        PullDownMenu {
            MenuItem {
                //% "Reload"
                text: qsTrId("spotime-me-reload")
                onClicked: page.load()
            }
        }

        header: Column {
            width: list.width
            PageHeader {
                //% "Play on"
                title: qsTrId("spotime-he-devices")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                //% "Your devices with Spotify open. Tap one to continue playback there."
                text: qsTrId("spotime-la-devices-hint")
            }
            Label {
                visible: !!(page.error && page.error.kind)
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                color: Theme.errorColor
                text: Errors.text(page.error)
            }
            Item { width: 1; height: Theme.paddingMedium }
        }

        delegate: ListItem {
            id: item
            contentHeight: Theme.itemSizeMedium
            onClicked: page.choose(index)

            Icon {
                id: icon
                x: Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                source: page.iconFor(model.type)
                highlighted: item.highlighted || model.active
            }
            Column {
                anchors {
                    left: icon.right; leftMargin: Theme.paddingLarge
                    right: parent.right; rightMargin: Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }
                Label {
                    width: parent.width
                    truncationMode: TruncationMode.Fade
                    color: item.highlighted || model.active ? Theme.highlightColor : Theme.primaryColor
                    font.bold: model.active
                    text: model.isThis
                          //% "This phone"
                          ? qsTrId("spotime-la-this-phone")
                          : model.name
                }
                Label {
                    width: parent.width
                    visible: text.length > 0
                    font.pixelSize: Theme.fontSizeExtraSmall
                    color: Theme.secondaryColor
                    text: model.active
                          //% "Playing here"
                          ? qsTrId("spotime-la-device-active")
                          : ""
                }
            }
        }

        BusyIndicator {
            anchors.centerIn: parent
            size: BusyIndicatorSize.Large
            running: page.busy && devices.count === 0
        }
        VerticalScrollDecorator { }
    }
}
