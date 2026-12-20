// SPDX-License-Identifier: GPL-3.0-only
// MPRIS: the lock screen, the events view, headset and Bluetooth buttons control Spotime.
import QtQuick 2.6
import Amber.Mpris 1.0

MprisPlayer {
    id: mpris

    readonly property var player: backend.player
    readonly property var track: player.track || null
    readonly property string state_: player.state || "stopped"
    // Only while this phone is the playing device.
    readonly property bool here: backend.ready && player.active === true && !!track

    serviceName: "harbour-spotime"
    identity: "Spotime"
    desktopEntry: "harbour-spotime"
    supportedUriSchemes: []
    supportedMimeTypes: []

    // MPRIS clients read CanControl once (it never changes by spec): always on, otherwise
    // the lock screen and headset buttons ignore Spotime if it started without music.
    canControl: true
    canPlay: here && state_ !== "playing"
    canPause: here && state_ === "playing"
    canGoNext: here
    canGoPrevious: here
    canSeek: here && !!track && track.durationMs > 0
    hasShuffle: true
    hasLoopStatus: true
    shuffle: player.shuffle === true
    loopStatus: player.repeat === "track" ? Mpris.LoopTrack
              : player.repeat === "context" ? Mpris.LoopPlaylist : Mpris.LoopNone

    playbackStatus: !here ? Mpris.Stopped
                  : state_ === "playing" || state_ === "loading" ? Mpris.Playing : Mpris.Paused

    function positionNow() {
        var p = player.positionMs || 0
        if (state_ === "playing")
            p += Date.now() - syncedAt
        return track && track.durationMs > 0 ? Math.min(p, track.durationMs) : p
    }
    property real syncedAt: Date.now()

    // MprisPlayer has no default property: attach the Connections as a named one.
    property Connections playerSync: Connections {
        target: backend
        onPlayerChanged: {
            mpris.syncedAt = Date.now()
            mpris.position = mpris.player.positionMs || 0
        }
    }

    onTrackChanged: {
        var t = track
        metaData.trackId = t ? "/org/spotime/track/" + t.uri.replace(/[^A-Za-z0-9]/g, "_") : ""
        metaData.title = t ? t.name : ""
        metaData.contributingArtist = t ? t.artists : ""
        metaData.albumTitle = t ? t.album : ""
        metaData.artUrl = t ? t.image : ""
        metaData.duration = t ? t.durationMs : 0
    }

    onPositionRequested: position = positionNow()
    onPlayRequested: backend.resume()
    onPauseRequested: backend.pause()
    onPlayPauseRequested: state_ === "playing" ? backend.pause() : backend.resume()
    onStopRequested: backend.pause()
    onNextRequested: backend.next()
    onPreviousRequested: backend.previous()
    onSeekRequested: {
        var p = Math.max(0, positionNow() + offset)
        backend.seek(p)
        seeked(p)
    }
    onSetPositionRequested: {
        backend.seek(position)
        seeked(position)
    }
    onShuffleRequested: backend.send("setShuffle", { enabled: shuffle })
    onLoopStatusRequested: backend.send("setRepeat", {
        mode: loopStatus === Mpris.LoopTrack ? "track"
            : loopStatus === Mpris.LoopPlaylist ? "context" : "off" })
}
