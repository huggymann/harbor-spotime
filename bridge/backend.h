// SPDX-License-Identifier: GPL-3.0-only
// The QML-facing side of spotime-core: starts the core, sends JSON requests, turns its events
// into Qt signals and properties on the GUI thread. Keeps the Soloist API key in Sailfish
// Secrets; QML hands it over once and never reads it back.
#ifndef SPOTIME_BACKEND_H
#define SPOTIME_BACKEND_H

#include <QObject>
#include <QVariantMap>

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
    // Secrets could not keep the key: it must be entered at every start
    Q_PROPERTY(bool secretsFailed READ secretsFailed NOTIFY secretsFailedChanged)

public:
    explicit Backend(QObject *parent = nullptr);
    ~Backend() override;

    bool running() const { return m_running; }
    QVariantMap engine() const { return m_engine; }
    bool ready() const;
    QVariantMap player() const { return m_player; }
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

signals:
    void engineChanged();
    void playerChanged();
    void secretsFailedChanged();
    void reply(int id, bool ok, const QVariant &result, const QVariantMap &error);
    // Any event other than a reply, engine, player or the secret.
    void event(const QString &name, const QVariantMap &data);

private:
    Q_INVOKABLE void onCoreMessage(const QByteArray &json);
    static void coreCallback(const char *json, void *userData);
    void setSecretsFailed(bool failed);

    SecretStore *m_secrets;
    bool m_running = false;
    int m_nextId = 1;
    QVariantMap m_engine;
    QVariantMap m_player;
    bool m_secretsFailed = false;
};

#endif
