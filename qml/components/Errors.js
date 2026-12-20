// SPDX-License-Identifier: GPL-3.0-only
.pragma library

// A user-facing text for a core error {kind, message}.
function text(error) {
    if (!error || !error.kind)
        return ""
    switch (error.kind) {
    //% "No connection to Spotify. Check the internet connection."
    case "network": return qsTrId("spotime-la-err-network")
    //% "Spotify does not offer its playback engine for this device."
    case "engineUnsupported": return qsTrId("spotime-la-err-engine-unsupported")
    case "engineBroken":
        if ((error.message || "").indexOf("libatomic") >= 0)
            //% "The playback engine needs the system package libatomic. Reinstall Spotime or install libatomic."
            return qsTrId("spotime-la-err-libatomic")
        //% "The playback engine does not start: %1"
        return qsTrId("spotime-la-err-engine-broken").arg(error.message || "")
    //% "The download from Spotify was incomplete or not a playback engine. Please try again."
    case "badDownload": return qsTrId("spotime-la-err-bad-download")
    //% "Spotify's server did not deliver the engine (%1). Please try again later."
    case "http": return qsTrId("spotime-la-err-http").arg(error.message || "")
    //% "Could not save the engine: %1"
    case "io": return qsTrId("spotime-la-err-io").arg(error.message || "")
    //% "That does not look like a Soloist key. Copy it again from the developer dashboard."
    case "badKey": return qsTrId("spotime-la-err-bad-key")
    //% "This engine version has expired. Update it to keep listening."
    case "engineExpired": return qsTrId("spotime-la-err-expired")
    //% "The playback engine stopped unexpectedly."
    case "engineStopped": return qsTrId("spotime-la-err-engine-stopped")
    //% "Spotime could not connect to the playback engine."
    case "engineNoApi": return qsTrId("spotime-la-err-engine-api")
    //% "The playback engine reported: %1"
    case "engineError": return qsTrId("spotime-la-err-engine-error").arg(error.message || "")
    //% "The player is not ready yet."
    case "notReady": return qsTrId("spotime-la-err-not-ready")
    //% "That is not a Spotify song, album or playlist link. In Spotify use Share → Copy link."
    case "badLink": return qsTrId("spotime-la-err-bad-link")
    default:
        //% "Something went wrong: %1"
        return qsTrId("spotime-la-err-other").arg(error.message || error.kind)
    }
}
