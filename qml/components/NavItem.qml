// SPDX-License-Identifier: GPL-3.0-only
// A row that opens a page: icon, title, optional description, and a chevron.
import QtQuick 2.6
import Sailfish.Silica 1.0

BackgroundItem {
    id: root

    property string icon: ""
    property string title: ""
    property string description: ""

    width: parent ? parent.width : 0
    height: Math.max(Theme.itemSizeSmall, texts.height + 2 * Theme.paddingMedium)

    Icon {
        id: leading
        x: Theme.horizontalPageMargin
        anchors.verticalCenter: parent.verticalCenter
        source: root.icon
        highlighted: root.highlighted
    }
    Column {
        id: texts
        anchors {
            left: leading.right; leftMargin: Theme.paddingLarge
            right: chevron.left; rightMargin: Theme.paddingSmall
            verticalCenter: parent.verticalCenter
        }
        Label {
            width: parent.width
            truncationMode: TruncationMode.Fade
            color: root.highlighted ? Theme.highlightColor : Theme.primaryColor
            text: root.title
        }
        Label {
            width: parent.width
            visible: text.length > 0
            wrapMode: Text.Wrap
            font.pixelSize: Theme.fontSizeExtraSmall
            color: root.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
            text: root.description
        }
    }
    Icon {
        id: chevron
        anchors { right: parent.right; rightMargin: Theme.horizontalPageMargin; verticalCenter: parent.verticalCenter }
        source: "image://theme/icon-m-right"
        highlighted: root.highlighted
    }
}
