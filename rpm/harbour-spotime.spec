# SPDX-License-Identifier: GPL-3.0-only
Name:       harbour-spotime
Summary:    Unofficial music streaming client for Sailfish OS
Version:    1.0.1
Release:    1
License:    GPLv3
URL:        https://github.com/huggymann/harbor-spotime
Source0:    %{name}-%{version}.tar.bz2
# The Rust crates of Cargo.lock (scripts/make-vendor.sh): OBS builds without network.
Source1:    vendor.tar.xz
Requires:   sailfishsilica-qt5 >= 0.10.9
# The stored login lives in Sailfish Secrets.
Requires:   sailfishsecretsdaemon
Requires:   sailfishsecretsdaemon-secretsplugins-default
# Lock screen and headset controls (MPRIS).
Requires:   amber-qml-plugin-mpris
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
BuildRequires:  pkgconfig(Qt5DBus)
BuildRequires:  pkgconfig(Qt5Network)
BuildRequires:  pkgconfig(sailfishsecrets)
BuildRequires:  pkgconfig(libresourceqt5)
BuildRequires:  desktop-file-utils
# The Rust core is built here unless a prebuilt one is in target/ (scripts/sdk-build.sh).
# Sailfish OS 5.1 and 5.2 ship Rust 1.75 (core/Cargo.toml: rust-version).
BuildRequires:  rust >= 1.75
BuildRequires:  cargo

%description
Native Sailfish OS client for Spotify Premium accounts: search, library,
player, queue, lock screen controls, Spotify Connect and offline playing of
songs you listened to. Playback runs on Spotify Soloist, Spotify's official
engine, which the app downloads from Spotify on request. Not affiliated with
or supported by Spotify.

# Metadata for SailfishOS:Chum (github.com/sailfishos-chum/main, Metadata.md).
%if 0%{?_chum}
Title: Spotime
Type: desktop-application
Categories:
 - AudioVideo
 - Audio
 - Player
Custom:
  Repo: https://github.com/huggymann/harbor-spotime
PackageIcon: https://github.com/huggymann/harbor-spotime/raw/main/icons/172x172/harbour-spotime.png
AIRating: V
AINote: Written with Claude (Anthropic) under the maintainer's direction; tested on a phone
Links:
  Homepage: https://github.com/huggymann/harbor-spotime
  Help: https://github.com/huggymann/harbor-spotime#-faq
  Bugtracker: https://github.com/huggymann/harbor-spotime/issues
%endif

%prep
%setup -q -n %{name}-%{version}

%build
%ifarch aarch64
%define rust_triple aarch64-unknown-linux-gnu
%endif
%ifarch %{arm}
%define rust_triple armv7-unknown-linux-gnueabihf
%endif
%ifarch %{ix86}
%define rust_triple i686-unknown-linux-gnu
%endif
# The Rust core: prebuilt by scripts/build-core.sh for GitHub builds (docs/build.md); built
# here from the vendored crates on OBS (Chum), with Jolla's Rust in scratchbox2.
if [ ! -f target/%{rust_triple}/release/libspotime_core.a ]; then
    rm -rf vendor
    tar -xJf %{SOURCE1}
    mkdir -p .cargo
    cat >> .cargo/config.toml <<'CARGO'

[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CARGO
    # Scratchbox2: rustc must be told which architecture to emit.
    export SB2_RUST_TARGET_TRIPLE=%{rust_triple}
    export CARGO_HOME="$PWD/.cargo-home"
    # Scratchbox's /tmp can lose rustc's temporary files.
    export TMPDIR="$PWD/.tmp"
    mkdir -p "$TMPDIR"
    # One job: OBS stops builds after 30 minutes without output, and parallel rustc under
    # emulation stalls.
    # C code (ring) through the target's own gcc: inside scratchbox2 there is no
    # <triple>-gcc cross compiler, which the cc crate would look for otherwise.
    env "CC_%{rust_triple}=gcc" "AR_%{rust_triple}=ar" \
        cargo build --offline --locked --release -j1 --target %{rust_triple} -p spotime-core
fi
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
* Mon Dec 21 2026 Spotime contributors - 1.0.1-1
- Builds from source with Sailfish OS's own Rust 1.75 and without network, for
  SailfishOS:Chum; the release carries the Rust crates (vendor.tar.xz)
- Chum metadata: title, categories, icon, links

* Sun Dec 20 2026 Spotime contributors - 1.0.0-1
- First public release: search, library, player, queue, lock screen and headset
  controls, Spotify Connect devices, offline playing from the engine cache, offline
  mode, engine self-update, English and German
- Plugging in headphones no longer pauses playback (only unplugging does)
- RPMs for aarch64, armv7hl and i486 (emulator) built on GitHub Actions

* Sun Dec 20 2026 Spotime contributors - 0.9.1-1
- Log line when the engine is up to date; storage size shows its value reliably

* Sun Dec 20 2026 Spotime contributors - 0.9.0-1
- Stage 6: play on other Spotify Connect devices and back (player pull-down menu)
- German translation

* Sun Dec 20 2026 Spotime contributors - 0.8.1-1
- Engine updates itself in the background (twice-daily check, Wi-Fi download)
- New home page (search, library, offline), settings hold engine, account and about
- Mini-player no longer covers the page; lists stay open while playing; shuffle on albums

* Sun Dec 20 2026 Spotime contributors - 0.7.0-1
- Stage 5: offline mode, songs available offline (played here), settings for offline storage

* Sun Dec 20 2026 Spotime contributors - 0.6.2-1
- Swipe a song from right to left to add it to the queue
- Stage 4: mini-player, queue (up next, add to queue), shuffle, repeat
- Lock screen and headset controls (MPRIS); pause on calls and unplugged headphones

* Sun Dec 20 2026 Spotime contributors - 0.5.0-1
- Stage 3b: library (liked songs, playlists, albums, recently played), playlist, album and artist pages
- Play from any song in its album or playlist; like songs; more search results

* Sun Dec 20 2026 Spotime contributors - 0.4.3-1
- Music volume: follow Sailfish's media volume (keys, Settings) with the engine's volume

* Sun Dec 20 2026 Spotime contributors - 0.4.1-1
- Music volume: claim the player audio resource for the engine (volume keys, media volume)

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
