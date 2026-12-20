// SPDX-License-Identifier: GPL-3.0-only
#include "mediavolume.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusReply>
#include <QDBusVariant>
#include <QList>
#include <QStandardPaths>

namespace {
const QString kConnection = QStringLiteral("spotime-pulse");
const QString kPath = QStringLiteral("/com/meego/mainvolume2");
const QString kInterface = QStringLiteral("com.Meego.MainVolume2");

QDBusConnection bus()
{
    return QDBusConnection(kConnection);
}

quint32 readProperty(const QString &name, bool *ok)
{
    QDBusMessage call = QDBusMessage::createMethodCall(QString(), kPath,
        QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("Get"));
    call << kInterface << name;
    const QDBusMessage reply = bus().call(call, QDBus::Block, 2000);
    *ok = reply.type() == QDBusMessage::ReplyMessage && !reply.arguments().isEmpty();
    if (!*ok)
        return 0;
    return reply.arguments().first().value<QDBusVariant>().variant().toUInt();
}
} // namespace

MediaVolume::MediaVolume(QObject *parent)
    : QObject(parent)
{
}

int MediaVolume::toPercent(quint32 stepCount, quint32 currentStep)
{
    if (stepCount < 2)
        return -1;
    return int(qMin(currentStep, stepCount - 1) * 100 / (stepCount - 1));
}

bool MediaVolume::ensureConnected()
{
    if (m_connected && bus().isConnected())
        return true;
    QDBusConnection::disconnectFromPeer(kConnection);
    m_connected = false;

    const QString runtime = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    QDBusConnection peer = QDBusConnection::connectToPeer(
        QStringLiteral("unix:path=") + runtime + QStringLiteral("/pulse/dbus-socket"), kConnection);
    if (!peer.isConnected()) {
        qWarning("spotime: media volume not reachable");
        return false;
    }
    // PulseAudio sends its signals only to clients that ask for them.
    QDBusMessage listen = QDBusMessage::createMethodCall(QString(),
        QStringLiteral("/org/pulseaudio/core1"), QStringLiteral("org.PulseAudio.Core1"),
        QStringLiteral("ListenForSignal"));
    listen << QStringLiteral("com.Meego.MainVolume2.StepsUpdated")
           << QVariant::fromValue(QList<QDBusObjectPath>());
    peer.call(listen, QDBus::Block, 2000);
    peer.connect(QString(), kPath, kInterface, QStringLiteral("StepsUpdated"),
                 this, SLOT(onStepsUpdated(quint32,quint32)));
    m_connected = true;
    return true;
}

int MediaVolume::percent()
{
    if (!ensureConnected())
        return -1;
    bool okCount = false, okStep = false;
    const quint32 count = readProperty(QStringLiteral("StepCount"), &okCount);
    const quint32 step = readProperty(QStringLiteral("CurrentStep"), &okStep);
    if (!okCount || !okStep)
        return -1;
    m_percent = toPercent(count, step);
    return m_percent;
}

void MediaVolume::onStepsUpdated(quint32 stepCount, quint32 currentStep)
{
    const int p = toPercent(stepCount, currentStep);
    if (p < 0 || p == m_percent)
        return;
    m_percent = p;
    emit changed(p);
}
