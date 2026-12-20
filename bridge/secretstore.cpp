// SPDX-License-Identifier: GPL-3.0-only
#include "secretstore.h"

#include <Sailfish/Secrets/createcollectionrequest.h>
#include <Sailfish/Secrets/deletesecretrequest.h>
#include <Sailfish/Secrets/result.h>
#include <Sailfish/Secrets/secret.h>
#include <Sailfish/Secrets/secretmanager.h>
#include <Sailfish/Secrets/storedsecretrequest.h>
#include <Sailfish/Secrets/storesecretrequest.h>

using namespace Sailfish::Secrets;

namespace {

const QString Collection = QStringLiteral("harbourspotime");
const QString Name = QStringLiteral("login");

Secret::Identifier identifier()
{
    return Secret::Identifier(Name, Collection, SecretManager::DefaultEncryptedStoragePluginName);
}

// Calls `done` with the finished request, then deletes it.
template <typename R, typename F>
void run(R *request, F done)
{
    QObject::connect(request, &Request::statusChanged, request, [request, done]() {
        if (request->status() == Request::Finished) {
            done(request);
            request->deleteLater();
        }
    });
    request->startRequest();
}

} // namespace

SecretStore::SecretStore(QObject *parent)
    : QObject(parent)
    , m_manager(new SecretManager(this))
{
}

void SecretStore::ensureCollection(std::function<void(bool)> done)
{
    auto *request = new CreateCollectionRequest(this);
    request->setManager(m_manager);
    request->setCollectionName(Collection);
    request->setAccessControlMode(SecretManager::OwnerOnlyMode);
    request->setCollectionLockType(CreateCollectionRequest::DeviceLock);
    request->setDeviceLockUnlockSemantic(SecretManager::DeviceLockKeepUnlocked);
    request->setStoragePluginName(SecretManager::DefaultEncryptedStoragePluginName);
    request->setEncryptionPluginName(SecretManager::DefaultEncryptedStoragePluginName);
    request->setAuthenticationPluginName(SecretManager::DefaultAuthenticationPluginName);
    run(request, [done](CreateCollectionRequest *r) {
        const Result result = r->result();
        const bool ok = result.code() == Result::Succeeded
                || result.errorCode() == Result::CollectionAlreadyExistsError;
        if (!ok)
            qWarning("spotime: Secrets: collection: %s", qPrintable(result.errorMessage()));
        done(ok);
    });
}

void SecretStore::load()
{
    ensureCollection([this](bool ok) {
        if (!ok) {
            emit loaded(QByteArray(), QStringLiteral("collection"));
            return;
        }
        auto *request = new StoredSecretRequest(this);
        request->setManager(m_manager);
        request->setIdentifier(identifier());
        request->setUserInteractionMode(SecretManager::SystemInteraction);
        run(request, [this](StoredSecretRequest *r) {
            const Result result = r->result();
            if (result.code() == Result::Succeeded) {
                emit loaded(r->secret().data(), QString());
            } else if (result.errorCode() == Result::InvalidSecretError) {
                emit loaded(QByteArray(), QString()); // nothing stored yet
            } else {
                qWarning("spotime: Secrets: read: %s", qPrintable(result.errorMessage()));
                emit loaded(QByteArray(), QStringLiteral("read %1").arg(int(result.errorCode())));
            }
        });
    });
}

void SecretStore::remove(std::function<void(bool)> done)
{
    auto *request = new DeleteSecretRequest(this);
    request->setManager(m_manager);
    request->setIdentifier(identifier());
    request->setUserInteractionMode(SecretManager::SystemInteraction);
    run(request, [done](DeleteSecretRequest *r) {
        const Result result = r->result();
        done(result.code() == Result::Succeeded || result.errorCode() == Result::InvalidSecretError);
    });
}

void SecretStore::write(const QByteArray &data, std::function<void(bool)> done)
{
    Secret secret(identifier());
    secret.setData(data);
    secret.setType(Secret::TypeBlob);
    auto *request = new StoreSecretRequest(this);
    request->setManager(m_manager);
    request->setSecretStorageType(StoreSecretRequest::CollectionSecret);
    request->setUserInteractionMode(SecretManager::SystemInteraction);
    request->setSecret(secret);
    run(request, [done](StoreSecretRequest *r) {
        const bool ok = r->result().code() == Result::Succeeded;
        if (!ok)
            qWarning("spotime: Secrets: write: %s", qPrintable(r->result().errorMessage()));
        done(ok);
    });
}

void SecretStore::save(const QByteArray &data)
{
    // Secrets does not overwrite: delete, then store.
    ensureCollection([this, data](bool ok) {
        if (!ok) {
            emit saved(false);
            return;
        }
        remove([this, data](bool) { write(data, [this](bool ok) { emit saved(ok); }); });
    });
}

void SecretStore::clear()
{
    ensureCollection([this](bool ok) {
        if (!ok) {
            emit saved(false);
            return;
        }
        remove([this](bool ok) { emit saved(ok); });
    });
}
