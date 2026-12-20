// SPDX-License-Identifier: GPL-3.0-only
// One opaque blob (the core's stored login) in Sailfish Secrets: an owner-only collection,
// unlocked with the device lock. Never written anywhere else.
#ifndef SPOTIME_SECRETSTORE_H
#define SPOTIME_SECRETSTORE_H

#include <functional>

#include <QByteArray>
#include <QObject>

namespace Sailfish { namespace Secrets { class SecretManager; } }

class SecretStore : public QObject
{
    Q_OBJECT

public:
    explicit SecretStore(QObject *parent = nullptr);

    // Emits loaded(data, error): data empty if nothing is stored; error non-empty if Secrets
    // failed (then data is empty too).
    void load();
    // Replaces what is stored; emits saved(ok).
    void save(const QByteArray &data);
    // Deletes it; emits saved(ok).
    void clear();

signals:
    void loaded(const QByteArray &data, const QString &error);
    void saved(bool ok);

private:
    void ensureCollection(std::function<void(bool)> done);
    void remove(std::function<void(bool)> done);
    void write(const QByteArray &data, std::function<void(bool)> done);

    Sailfish::Secrets::SecretManager *m_manager;
};

#endif
