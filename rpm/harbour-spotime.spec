# SPDX-License-Identifier: GPL-3.0-only
Name:       harbour-spotime
Summary:    Unofficial music streaming client for Sailfish OS
Version:    0.4.0
Release:    1
License:    GPLv3
URL:        https://github.com/huggymann/harbor-spotime
Source0:    %{name}-%{version}.tar.bz2
Requires:   sailfishsilica-qt5 >= 0.10.9
# The stored login lives in Sailfish Secrets.
Requires:   sailfishsecretsdaemon
Requires:   sailfishsecretsdaemon-secretsplugins-default
# Spotify Soloist (the playback engine, downloaded by the app from Spotify) links it.
%ifarch aarch64 x86_64
Requires:   libatomic.so.1()(64bit)
%else
Requires:   libatomic.so.1
%endif
BuildRequires:  pkgconfig(sailfishapp) >= 1.0.2
BuildRequires:  pkgconfig(Qt5Core)
BuildRequires:  pkgconfig(Qt5Qml)
BuildRequires:  pkgconfig(Qt5Quick)
BuildRequires:  pkgconfig(sailfishsecrets)
BuildRequires:  desktop-file-utils

%description
Native Sailfish OS client for Spotify Premium accounts. Playback runs on
Spotify Soloist, Spotify's official engine, which the app downloads from
Spotify on request. Not affiliated with or supported by Spotify.

%prep
%setup -q -n %{name}-%{version}

%build
# The Rust core is prebuilt by scripts/build-core.sh (docs/build.md).
%ifarch aarch64
%define rust_triple aarch64-unknown-linux-gnu
%endif
%ifarch %{arm}
%define rust_triple armv7-unknown-linux-gnueabihf
%endif
%ifarch %{ix86}
%define rust_triple i686-unknown-linux-gnu
%endif
%qmake5 RUST_TRIPLE=%{rust_triple}
%make_build

%install
%qmake5_install
strip %{buildroot}%{_bindir}/%{name}
desktop-file-install --delete-original --dir %{buildroot}%{_datadir}/applications \
    %{buildroot}%{_datadir}/applications/*.desktop

%files
%defattr(-,root,root,-)
%{_bindir}/%{name}
%{_datadir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/*/apps/%{name}.png

%changelog
* Sun Dec 20 2026 Spotime contributors - 0.4.0-1
- Stage 3a: library sign-in with own Client ID (helper page on the Wi-Fi), search, play results

* Sun Dec 20 2026 Spotime contributors - 0.3.0-1
- Stage 2 rebuilt on Spotify Soloist: engine download, own key, pairing, player

* Sun Dec 20 2026 Spotime contributors - 0.2.0-1
- Stage 2: play a track from a link (play, pause, seek), cover action

* Sun Dec 20 2026 Spotime contributors - 0.0.8-1
- Device sign-in also grants library access; no IDs in the log

* Sat Dec 19 2026 Spotime contributors - 0.0.7-1
- Time limits and step log after the code is confirmed

* Sat Dec 19 2026 Spotime contributors - 0.0.6-1
- Sign in with a code on another device (spotify.com/pair); web sign-in under Advanced

* Sat Dec 19 2026 Spotime contributors - 0.0.5-1
- Normal sign-in never uses a Client ID; sign-in port 5588 like librespot

* Sat Dec 19 2026 Spotime contributors - 0.0.4-1
- Sign-in diagnostics: step log, page address, reload, open in browser

* Sat Dec 19 2026 Spotime contributors - 0.0.3-1
- Stage 1: sign-in on Spotify's page inside the app, own Client ID optional

* Sat Dec 19 2026 Spotime contributors - 0.0.2-1
- Stage 1: sign-in in the browser, stored login in Secrets
* Sat Dec 19 2026 Spotime contributors - 0.0.1-1
- Stage 0: skeleton app, Rust core with librespot, Docker build
