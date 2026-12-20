// SPDX-License-Identifier: GPL-3.0-only
// Follows Sailfish's media volume (volume keys, Settings) through PulseAudio's D-Bus interface
// com.Meego.MainVolume2. Soloist marks its stream "music", a role the media volume does not
// reach, so Spotime passes the level on to the engine's own volume instead.
#ifndef SPOTIME_MEDIAVOLUME_H
#define SPOTIME_MEDIAVOLUME_H

#include <QObject>

class MediaVolume : public QObject
{
    Q_OBJECT
public:
    explicit MediaVolume(QObject *parent = nullptr);

    // Connects if needed and returns the level in percent, or -1 if unavailable.
    int percent();

signals:
    void changed(int percent);

private slots:
    void onStepsUpdated(quint32 stepCount, quint32 currentStep);

private:
    bool ensureConnected();
    static int toPercent(quint32 stepCount, quint32 currentStep);

    bool m_connected = false;
    int m_percent = -1;
};

#endif
