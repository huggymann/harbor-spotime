// SPDX-License-Identifier: GPL-3.0-only
// Tells Sailfish's audio policy that the engine's stream is music: claims the "player" audio
// resource for the Soloist process while it plays, so the volume keys change the music volume
// (not the ringtone). Reports when a call or another player takes the audio, and when the
// output falls back to the speaker (headphones unplugged, Bluetooth gone).
#ifndef SPOTIME_AUDIOPOLICY_H
#define SPOTIME_AUDIOPOLICY_H

#include <QObject>

namespace ResourcePolicy {
class ResourceSet;
}

class AudioPolicy : public QObject
{
    Q_OBJECT
public:
    explicit AudioPolicy(QObject *parent = nullptr);

    // pid: the engine process (0 = not running); playing: whether audio is wanted now.
    void update(quint32 pid, bool playing);

signals:
    // A call or another player took the audio: pause.
    void lost();
    // Headphones/headset/Bluetooth output went away: pause.
    void unplugged();

private slots:
    void onRouteChanged(const QString &device, quint32 type);

private:
    void drop();

    ResourcePolicy::ResourceSet *m_set = nullptr;
    quint32 m_pid = 0;
    bool m_acquired = false;
    QString m_output;
};

#endif
