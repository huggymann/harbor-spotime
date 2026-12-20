# SPDX-License-Identifier: GPL-3.0-only
TARGET = harbour-spotime

VERSION = 0.8.1
DEFINES += APP_VERSION=\\\"$$VERSION\\\"

# id-based translations (qsTrId) like Jolla's apps; the base .ts holds the English (//% comments).
CONFIG += sailfishapp sailfishapp_i18n sailfishapp_i18n_idbased sailfishapp_i18n_unfinished c++14 link_pkgconfig
QT += dbus network
PKGCONFIG += sailfishapp sailfishsecrets libresourceqt5

# The Rust core is prebuilt by scripts/build-core.sh into target/<triple>/release; the spec
# passes RUST_TRIPLE.
isEmpty(RUST_TRIPLE): RUST_TRIPLE = x86_64-unknown-linux-gnu
CORE_LIB = $$PWD/target/$$RUST_TRIPLE/release/libspotime_core.a
!exists($$CORE_LIB): error("Missing $$CORE_LIB - run scripts/build-core.sh first")

QMAKE_CXXFLAGS += -fstack-protector-strong -D_FORTIFY_SOURCE=2
QMAKE_LFLAGS += -Wl,-z,relro,-z,now

INCLUDEPATH += $$PWD/core/include
LIBS += $$CORE_LIB -lpthread -ldl -lm
PRE_TARGETDEPS += $$CORE_LIB

SOURCES += \
    bridge/audiopolicy.cpp \
    bridge/backend.cpp \
    bridge/main.cpp \
    bridge/mediavolume.cpp \
    bridge/network.cpp \
    bridge/secretstore.cpp

HEADERS += \
    bridge/audiopolicy.h \
    bridge/backend.h \
    bridge/mediavolume.h \
    bridge/network.h \
    bridge/secretstore.h \
    core/include/spotime_core.h

DISTFILES += \
    qml/harbour-spotime.qml \
    qml/cover/CoverPage.qml \
    qml/pages/*.qml \
    qml/components/*.js \
    qml/components/*.qml \
    rpm/harbour-spotime.spec \
    harbour-spotime.desktop

SAILFISHAPP_ICONS = 86x86 108x108 128x128 172x172

licenses.files = LICENSE
licenses.path = /usr/share/$${TARGET}/licenses
INSTALLS += licenses

TRANSLATIONS += translations/harbour-spotime.ts \
    translations/harbour-spotime-de.ts
