// SPDX-License-Identifier: GPL-3.0-only
// The QML-facing side of spotime-core: starts the core, sends JSON requests, turns its events
// into Qt signals and properties on the GUI thread. Keeps the Soloist API key in Sailfish
// Secrets; QML hands it over once and never reads it back.
#ifndef SPOTIME_BACKEND_H
#define SPOTIME_BACKEND_H

#include <QObject>
#include <QList>
#include <QVariantMap>

class AudioPolicy;
class MediaVolume;
class Network;
class SecretStore;

class Backend : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool running READ running CONSTANT)
    // The playback engine (Spotify Soloist):
    // {state: "unknown"|"missing"|"downloading"|"stopped"|"starting"|"running"|"expired"|"failed",
    //  progress (0..1), version, expiresInDays, hasKey, loggedIn, active, deviceName,
    //  error: {kind, message}}
    Q_PROPERTY(QVariantMap engine READ engine NOTIFY engineChanged)
    // Ready to play: engine running and paired (signed in).
    Q_PROPERTY(bool ready READ ready NOTIFY engineChanged)
    // {state: "stopped"|"loading"|"playing"|"paused", positionMs, volume, shuffle, repeat,
    //  active, track: {uri, name, artists, album, image, durationMs} or null, error}
    Q_PROPERTY(QVariantMap player READ player NOTIFY playerChanged)
    // Library and search (Web API, own Client ID):
    // {state: "noClientId"|"signedOut"|"signingIn"|"ready", clientId, redirectUri,
    //  user: {id, name, image} or null, loginUrl, error}
    Q_PROPERTY(QVariantMap web READ web NOTIFY webChanged)
    // The engine's queue: {previous: [row], upcoming: [row]}, row {uri, title, subtitle, image, source}.
    Q_PROPERTY(QVariantMap queue READ queue NOTIFY queueChanged)
    // No network at all, and whether the connection is mobile data.
    Q_PROPERTY(bool online READ online NOTIFY networkChanged)
    Q_PROPERTY(bool mobile READ mobile NOTIFY networkChanged)
    // Secrets could not keep the key: it must be entered at every start
    Q_PROPERTY(bool secretsFailed READ secretsFailed NOTIFY secretsFailedChanged)

public:
    explicit Backend(QObject *parent = nullptr);
    ~Backend() override;

    bool running() const { return m_running; }
    QVariantMap engine() const { return m_engine; }
    bool ready() const;
    QVariantMap player() const { return m_player; }
    QVariantMap web() const { return m_web; }
    QVariantMap queue() const { return m_queue; }
    bool online() const;
    bool mobile() const;
    bool secretsFailed() const { return m_secretsFailed; }

    // Sends {"id": <returned id>, "cmd": cmd, ...args}; the answer arrives as reply(id, ...).
    // Returns -1 if the core is not running.
    Q_INVOKABLE int send(const QString &cmd, const QVariantMap &args = QVariantMap());

    // Engine setup.
    Q_INVOKABLE void installEngine();
    Q_INVOKABLE void setApiKey(const QString &key);
    Q_INVOKABLE void startEngine();
    // Forget the key and the engine's stored sign-in.
    Q_INVOKABLE void logout();

    // Player: uri is a link (open.spotify.com/…) or URI (spotify:track:…), album/playlist too.
    Q_INVOKABLE void play(const QString &uri);
    Q_INVOKABLE void pause();
    Q_INVOKABLE void resume();
    Q_INVOKABLE void next();
    Q_INVOKABLE void previous();
    Q_INVOKABLE void seek(int positionMs);

    // Library sign-in.
    Q_INVOKABLE void setClientId(const QString &clientId);
    Q_INVOKABLE void webLogin();
    // The address the other device's browser ended on.
    Q_INVOKABLE void webLoginPaste(const QString &url);
    Q_INVOKABLE void webCancel();
    Q_INVOKABLE void webLogout();
    // Web API requests answered by webResult(id, …): returns the id, or -1.
    Q_INVOKABLE int search(const QString &query, int offset = 0, const QString &types = QString());

signals:
    void engineChanged();
    void playerChanged();
    void webChanged();
    void queueChanged();
    void networkChanged();
    void webResult(int id, bool ok, const QVariant &result, const QVariantMap &error);
    // A failed request of the library sign-in (bad Client ID, bad pasted address …).
    void webRequestFailed(const QVariantMap &error);
    void secretsFailedChanged();
    void reply(int id, bool ok, const QVariant &result, const QVariantMap &error);
    // Any event other than a reply, engine, player or the secret.
    void event(const QString &name, const QVariantMap &data);

private:
    Q_INVOKABLE void onCoreMessage(const QByteArray &json);
    static void coreCallback(const char *json, void *userData);
    void setSecretsFailed(bool failed);

    SecretStore *m_secrets;
    AudioPolicy *m_audio;
    MediaVolume *m_volume;
    Network *m_network;
    void sendNetwork();
    bool m_playingHere = false;
    void applyVolume(int percent);
    void updateAudio();
    bool m_running = false;
    int m_nextId = 1;
    QVariantMap m_engine;
    QVariantMap m_player;
    QVariantMap m_web;
    QVariantMap m_queue;
    // Requests whose failure goes to webRequestFailed.
    QList<int> m_webRequests;
    bool m_secretsFailed = false;
};

#endif
