// SPDX-License-Identifier: GPL-3.0-only
#include "network.h"

#include <QNetworkConfiguration>
#include <QNetworkConfigurationManager>

Network::Network(QObject *parent)
    : QObject(parent)
    , m_manager(new QNetworkConfigurationManager(this))
{
    connect(m_manager, &QNetworkConfigurationManager::onlineStateChanged, this, &Network::update);
    connect(m_manager, &QNetworkConfigurationManager::configurationChanged, this, &Network::update);
    connect(m_manager, &QNetworkConfigurationManager::configurationAdded, this, &Network::update);
    connect(m_manager, &QNetworkConfigurationManager::configurationRemoved, this, &Network::update);
    update();
}

void Network::update()
{
    bool wifi = false;
    bool cellular = false;
    const auto active = m_manager->allConfigurations(QNetworkConfiguration::Active);
    for (const QNetworkConfiguration &c : active) {
        switch (c.bearerTypeFamily()) {
        case QNetworkConfiguration::BearerWLAN:
        case QNetworkConfiguration::BearerEthernet:
            wifi = true;
            break;
        case QNetworkConfiguration::Bearer2G:
        case QNetworkConfiguration::Bearer3G:
        case QNetworkConfiguration::Bearer4G:
            cellular = true;
            break;
        default:
            break;
        }
    }
    const bool online = m_manager->isOnline();
    // Wi-Fi wins when both are up (Sailfish routes through Wi-Fi then).
    const bool mobile = online && cellular && !wifi;
    if (online != m_online || mobile != m_mobile) {
        m_online = online;
        m_mobile = mobile;
        emit changed();
    }
}
