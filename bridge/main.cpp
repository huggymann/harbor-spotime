// SPDX-License-Identifier: GPL-3.0-only
#include <QGuiApplication>
#include <QQmlContext>
#include <QQuickView>
#include <QScopedPointer>

#include <sailfishapp.h>

#include "backend.h"

int main(int argc, char *argv[])
{
    // PulseAudio reads these into the stream properties of the engine's output (Soloist inherits
    // the environment). Role "x-maemo" is the one Sailfish's media volume (keys, Settings)
    // controls; with "music" the stream stays at 100 % (see x-maemo-stream-restore.table).
    qputenv("PULSE_PROP_application.icon_name", "harbour-spotime");
    qputenv("PULSE_PROP_media.role", "x-maemo");
    qputenv("PULSE_PROP_stream.description", "Music");

    QScopedPointer<QGuiApplication> app(SailfishApp::application(argc, argv));
    // Must match the .desktop's X-Sailjail OrganizationName/ApplicationName: Sailjail only lets
    // the app write to ~/.local/share/org.spotime/harbour-spotime (and the matching cache dir).
    app->setOrganizationName(QStringLiteral("org.spotime"));
    app->setApplicationName(QStringLiteral("harbour-spotime"));
    app->setApplicationVersion(QStringLiteral(APP_VERSION));

    Backend backend;

    QScopedPointer<QQuickView> view(SailfishApp::createView());
    view->rootContext()->setContextProperty(QStringLiteral("backend"), &backend);
    view->rootContext()->setContextProperty(QStringLiteral("appVersion"), QStringLiteral(APP_VERSION));
    view->setSource(SailfishApp::pathToMainQml());
    view->show();

    return app->exec();
}
