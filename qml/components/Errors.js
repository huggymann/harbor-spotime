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
    //% "That is not a Client ID. It is 32 letters and digits, shown on your app's page in the developer dashboard."
    case "invalidClientId": return qsTrId("spotime-la-err-invalid-client-id")
    case "badPaste":
    //% "That is not the address from the end of the sign-in. Copy the whole address (it contains “code=”)."
    case "badCallback": return qsTrId("spotime-la-err-bad-paste")
    //% "That address belongs to an older sign-in attempt. Start the sign-in again."
    case "stateMismatch": return qsTrId("spotime-la-err-state-mismatch")
    //% "The sign-in was cancelled in the browser."
    case "accessDenied": return qsTrId("spotime-la-err-access-denied")
    //% "The sign-in has expired. Please sign in again."
    case "invalidGrant": return qsTrId("spotime-la-err-invalid-grant")
    //% "Spotify does not accept this Client ID. Check it and the redirect URI in the developer dashboard."
    case "invalidClient": return qsTrId("spotime-la-err-invalid-client")
    //% "Your account is not allowed in this developer app. In the dashboard, add your account's e-mail under “User Management”."
    case "notAllowlisted": return qsTrId("spotime-la-err-not-allowlisted")
    //% "Spotify asks to wait a moment. Please try again in a minute."
    case "rateLimited": return qsTrId("spotime-la-err-rate-limited")
    //% "The sign-in is no longer valid. Please sign in again."
    case "unauthorized": return qsTrId("spotime-la-err-unauthorized")
    //% "Spotify refused this request."
    case "forbidden": return qsTrId("spotime-la-err-forbidden")
    //% "Not found on Spotify."
    case "notFound": return qsTrId("spotime-la-err-not-found")
    //% "Library and search are not set up yet."
    case "webNotReady": return qsTrId("spotime-la-err-web-not-ready")
    //% "Another app uses port 5588 on this phone. Close it and try again."
    case "portInUse": return qsTrId("spotime-la-err-port-in-use")
    //% "The sign-in took too long. Please start it again."
    case "loginTimeout": return qsTrId("spotime-la-err-login-timeout")
    //% "Spotime could not wait for the sign-in: %1"
    case "listenFailed": return qsTrId("spotime-la-err-listen-failed").arg(error.message || "")
    //% "This phone is not listed as a Spotify device yet. Wait a moment and try again."
    case "deviceNotFound": return qsTrId("spotime-la-err-device-not-found")
    //% "Offline mode: only songs available offline play. Switch it off in the pulley menu or Settings."
    case "offlineOnly": return qsTrId("spotime-la-err-offline-only")
    default:
        //% "Something went wrong: %1"
        return qsTrId("spotime-la-err-other").arg(error.message || error.kind)
    }
}
