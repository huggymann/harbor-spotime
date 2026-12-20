// SPDX-License-Identifier: GPL-3.0-only
#include "audiopolicy.h"

#include <QDBusConnection>
#include <QDBusMessage>

#include <policy/audio-resource.h>
#include <policy/resource-set.h>

namespace {
const QString kRouteService = QStringLiteral("org.nemomobile.Route.Manager");
const QString kRoutePath = QStringLiteral("/org/nemomobile/Route/Manager");
const QString kRouteInterface = QStringLiteral("org.nemomobile.Route.Manager");
// Route type bits, as the Route Manager sends them (seen on an Xperia 10 III, SFOS 5.1): 0x1 an
// output (speaker, headset …), 0x2 an input, 0x4 built in, 0x8 wired, 0x2000000 available,
// 0x8000000 active. Most signals only announce what is available (plugging in a headset also
// announces "speaker" as available); only an active output means the sound now goes there.
const quint32 kOutput = 0x1;
const quint32 kActive = 0x8000000;

bool isSpeaker(const QString &device)
{
    return device == QLatin1String("speaker") || device == QLatin1String("earpiece");
}
} // namespace

AudioPolicy::AudioPolicy(QObject *parent)
    : QObject(parent)
{
    QDBusConnection system = QDBusConnection::systemBus();
    system.connect(kRouteService, kRoutePath, kRouteInterface, QStringLiteral("AudioRouteChanged"),
                   this, SLOT(onRouteChanged(QString,quint32)));
    const QDBusMessage reply = system.call(QDBusMessage::createMethodCall(
        kRouteService, kRoutePath, kRouteInterface, QStringLiteral("ActiveRoutes")), QDBus::Block, 2000);
    if (reply.type() == QDBusMessage::ReplyMessage && !reply.arguments().isEmpty())
        m_output = reply.arguments().first().toString();
}

void AudioPolicy::onRouteChanged(const QString &device, quint32 type)
{
    if (!(type & kOutput) || !(type & kActive))
        return;
    const bool wasExternal = !m_output.isEmpty() && !isSpeaker(m_output);
    m_output = device;
    // Back to the phone's own speaker from headphones, a headset or Bluetooth: pause, as other
    // players do, instead of playing out loud.
    if (wasExternal && isSpeaker(device))
        emit unplugged();
}

void AudioPolicy::update(quint32 pid, bool playing)
{
    if (pid != m_pid) {
        drop();
        m_pid = pid;
        if (pid != 0) {
            m_set = new ResourcePolicy::ResourceSet(QStringLiteral("player"), this);
            // The set owns the resource. The stream is matched by the engine's process id.
            auto *audio = new ResourcePolicy::AudioResource(QStringLiteral("player"));
            audio->setProcessID(pid);
            audio->setStreamTag(QStringLiteral("media.name"), QStringLiteral("*"));
            m_set->addResourceObject(audio);
            connect(m_set, &ResourcePolicy::ResourceSet::lostResources, this, [this]() {
                if (m_acquired)
                    emit lost();
            });
        }
    }
    if (!m_set)
        return;
    if (playing && !m_acquired) {
        m_acquired = m_set->acquire();
    } else if (!playing && m_acquired) {
        m_set->release();
        m_acquired = false;
    }
}

void AudioPolicy::drop()
{
    if (m_set) {
        if (m_acquired)
            m_set->release();
        m_set->deleteLater();
        m_set = nullptr;
    }
    m_acquired = false;
}
