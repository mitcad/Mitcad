#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Ubuntu 24.04 system packages for building and testing Mitcad. Run as root.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq \
  build-essential cmake ninja-build pkg-config git curl zip unzip tar rsync ccache \
  autoconf autoconf-archive automake libtool python3-venv \
  libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxext-dev libxi-dev libxrandr-dev \
  libxcursor-dev libxinerama-dev libxkbcommon-dev libxkbcommon-x11-0 libxcb-cursor0 \
  libxcb-icccm4 libxcb-image0 libxcb-keysyms1 libxcb-render-util0 libxcb-xinerama0 \
  libxcb-xkb1 libxcb-shape0 libxcb-randr0 libfontconfig1-dev libfreetype-dev libdbus-1-3 \
  mesa-utils gdb xdotool xvfb x11-xkb-utils x11-utils x11-apps librsvg2-bin imagemagick fonts-noto-cjk
# The MQTT broker of the live updates' tests (mitcad#89), a test tool: each
# test starts its own on free ports, so the system service is not needed.
apt-get install -y -qq mosquitto mosquitto-clients
systemctl disable --now mosquitto 2> /dev/null || true
# Weston (MIT), a test tool: tools/ui-sketch-idle-memory-wayland-test.sh
# starts a headless compositor of its own for native Wayland (mitcad#2489);
# without it that test notes so and passes.
apt-get install -y -qq weston
# Openbox, a test tool run on the test's own Xvfb display (a program the
# test starts, not linked into MitCad nor shipped with it):
# tools/ui-floating-panel-owner-test.sh reads the floated panels' EWMH
# properties as a window manager keeps them (mitcad#4368); without it that
# test notes so and reads them with no window manager.
apt-get install -y -qq --no-install-recommends openbox
# pdftotext (poppler), a test tool: tools/ui-shortcut-sequences-test.sh reads
# the shortcut overview's PDFs with it (mitcad#2096).
apt-get install -y -qq --no-install-recommends poppler-utils
# The live updates' keychain (mitcad#89, cmake/Keychain.cmake): libsecret's
# headers for building QtKeychain (the library itself is loaded at run time,
# when the system has it); GNOME's keyring as a Secret Service for
# tools/ui-live-test.sh, a test tool started by the test in a D-Bus session
# of its own.
apt-get install -y -qq --no-install-recommends libsecret-1-dev gnome-keyring
# The Chromium Embedded Framework (Insert > Component from Web's web browser
# component, mitcad#1579): the system libraries CEF's libcef loads, for the
# build's tests (every desktop with a browser has them).
apt-get install -y -qq --no-install-recommends \
  libnss3 libnspr4 libatk1.0-0t64 libatk-bridge2.0-0t64 libcups2t64 libxcomposite1 libxdamage1 \
  libxfixes3 libxrandr2 libxtst6 libxshmfence1 libgbm1 libdrm2 libpango-1.0-0 libcairo2 libasound2t64
# The Linux system packages' prototype (mitcad#5282,
# packaging/linux/make-linux-packages.sh): rpmbuild for the .rpm (dpkg-deb
# and dpkg-shlibdeps for the .deb come with build-essential's dpkg-dev).
apt-get install -y -qq --no-install-recommends rpm
echo "System packages installed."
