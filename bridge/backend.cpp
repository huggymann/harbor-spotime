// SPDX-License-Identifier: GPL-3.0-only
#include "backend.h"

#include <QDir>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>

#include "secretstore.h"
#include "spotime_core.h"

Backend::Backend(QObject *parent)
    : QObject(parent)
    , m_secrets(new SecretStore(this))
{
    m_engine.insert(QStringLiteral("state"), QStringLiteral("unknown"));

    const QString dataDir = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    const QString cacheDir = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
    QDir().mkpath(dataDir);
    QDir().mkpath(cacheDir);

    QJsonObject config;
    config.insert(QStringLiteral("dataDir"), dataDir);
    config.insert(QStringLiteral("cacheDir"), cacheDir);
    const QByteArray json = QJsonDocument(config).toJson(QJsonDocument::Compact);

    m_running = spotime_core_start(json.constData(), &Backend::coreCallback, this) == 0;
    if (!m_running)
        qWarning("spotime: core did not start");

    // The stored key (or nothing) goes to the core once; it decides what to start.
    connect(m_secrets, &SecretStore::loaded, this, [this](const QByteArray &data, const QString &error) {
        setSecretsFailed(!error.isEmpty());
        QVariantMap args;
        args.insert(QStringLiteral("secret"),
                    data.isEmpty() ? QVariant() : QVariant(QString::fromUtf8(data)));
        send(QStringLiteral("init"), args);
    });
    connect(m_secrets, &SecretStore::saved, this, [this](bool ok) { setSecretsFailed(!ok); });

    if (m_running)
        m_secrets->load();
}

Backend::~Backend()
{
    // Stops the engine and joins the core thread: no callback reaches this object afterwards.
    spotime_core_stop();
}

bool Backend::ready() const
{
    return m_engine.value(QStringLiteral("state")).toString() == QLatin1String("running")
        && m_engine.value(QStringLiteral("loggedIn")).toBool();
}

void Backend::setSecretsFailed(bool failed)
{
    if (m_secretsFailed != failed) {
        m_secretsFailed = failed;
        emit secretsFailedChanged();
    }
}

int Backend::send(const QString &cmd, const QVariantMap &args)
{
    if (!m_running)
        return -1;
    QJsonObject request = QJsonObject::fromVariantMap(args);
    const int id = m_nextId++;
    request.insert(QStringLiteral("id"), id);
    request.insert(QStringLiteral("cmd"), cmd);
    const QByteArray json = QJsonDocument(request).toJson(QJsonDocument::Compact);
    return spotime_core_send(json.constData()) == 0 ? id : -1;
}

void Backend::installEngine()
{
    send(QStringLiteral("installEngine"));
}

void Backend::setApiKey(const QString &key)
{
    QVariantMap args;
    args.insert(QStringLiteral("key"), key.trimmed());
    send(QStringLiteral("setApiKey"), args);
}

void Backend::startEngine()
{
    send(QStringLiteral("startEngine"));
}

void Backend::logout()
{
    send(QStringLiteral("logout"));
}

void Backend::play(const QString &uri)
{
    QVariantMap args;
    args.insert(QStringLiteral("uri"), uri);
    send(QStringLiteral("play"), args);
}

void Backend::pause()
{
    send(QStringLiteral("pause"));
}

void Backend::resume()
{
    send(QStringLiteral("resume"));
}

void Backend::next()
{
    send(QStringLiteral("next"));
}

void Backend::previous()
{
    send(QStringLiteral("previous"));
}

void Backend::seek(int positionMs)
{
    QVariantMap args;
    args.insert(QStringLiteral("positionMs"), qMax(0, positionMs));
    send(QStringLiteral("seek"), args);
}

void Backend::setClientId(const QString &clientId)
{
    QVariantMap args;
    args.insert(QStringLiteral("clientId"), clientId.trimmed());
    m_webRequests.append(send(QStringLiteral("setClientId"), args));
}

void Backend::webLogin()
{
    m_webRequests.append(send(QStringLiteral("webLogin")));
}

void Backend::webLoginPaste(const QString &url)
{
    QVariantMap args;
    args.insert(QStringLiteral("url"), url.trimmed());
    m_webRequests.append(send(QStringLiteral("webLoginPaste"), args));
}

void Backend::webCancel()
{
    send(QStringLiteral("webCancel"));
}

void Backend::webLogout()
{
    send(QStringLiteral("webLogout"));
}

int Backend::search(const QString &query, int offset, const QString &types)
{
    QVariantMap args;
    args.insert(QStringLiteral("query"), query);
    args.insert(QStringLiteral("offset"), qMax(0, offset));
    if (!types.isEmpty())
        args.insert(QStringLiteral("types"), types);
    return send(QStringLiteral("search"), args);
}

// Core thread: copy the text and hand it to the GUI thread.
void Backend::coreCallback(const char *json, void *userData)
{
    auto *self = static_cast<Backend *>(userData);
    QMetaObject::invokeMethod(self, "onCoreMessage", Qt::QueuedConnection,
                              Q_ARG(QByteArray, QByteArray(json)));
}

void Backend::onCoreMessage(const QByteArray &json)
{
    const QJsonObject obj = QJsonDocument::fromJson(json).object();
    const QString name = obj.value(QStringLiteral("event")).toString();
    if (name == QLatin1String("reply")) {
        const int id = obj.value(QStringLiteral("id")).toInt(-1);
        const bool ok = obj.value(QStringLiteral("ok")).toBool();
        const QVariantMap error = obj.value(QStringLiteral("error")).toObject().toVariantMap();
        if (m_webRequests.removeOne(id) && !ok)
            emit webRequestFailed(error);
        emit reply(id, ok, obj.value(QStringLiteral("result")).toVariant(), error);
    } else if (name == QLatin1String("webState")) {
        m_web = obj.toVariantMap();
        m_web.remove(QStringLiteral("event"));
        emit webChanged();
    } else if (name == QLatin1String("web")) {
        // The answer to a Web API request (search …).
        emit webResult(obj.value(QStringLiteral("id")).toInt(-1),
                       obj.value(QStringLiteral("ok")).toBool(),
                       obj.value(QStringLiteral("result")).toVariant(),
                       obj.value(QStringLiteral("error")).toObject().toVariantMap());
    } else if (name == QLatin1String("engine")) {
        m_engine = obj.toVariantMap();
        m_engine.remove(QStringLiteral("event"));
        emit engineChanged();
    } else if (name == QLatin1String("player")) {
        m_player = obj.toVariantMap();
        m_player.remove(QStringLiteral("event"));
        emit playerChanged();
    } else if (name == QLatin1String("secret")) {
        // The stored key: straight to Secrets, never to QML or a log.
        const QJsonValue data = obj.value(QStringLiteral("data"));
        if (data.isString())
            m_secrets->save(data.toString().toUtf8());
        else
            m_secrets->clear();
    } else if (!name.isEmpty()) {
        emit event(name, obj.toVariantMap());
    }
}
