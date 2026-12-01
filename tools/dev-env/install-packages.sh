#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# System packages for building and testing Mitcad on Ubuntu 24.04 and Arch
# Linux (including its derivatives). Run as root.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

# The two families need different package names for the same tools, and one
# Debian package can be several Arch ones (and the other way round): add()
# takes the apt names, then the pacman names after "--", so each group stays
# together with the reason it is installed. A few apt groups keep their
# original --no-install-recommends behaviour.
APT_PACKAGES=()
APT_NO_RECOMMENDS_PACKAGES=()
PACMAN_PACKAGES=()
add_packages() {
  local package apt_list=APT_PACKAGES
  if [ "${1:-}" = "--no-recommends" ]; then
    apt_list=APT_NO_RECOMMENDS_PACKAGES
    shift
  fi
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    if [ "$apt_list" = APT_PACKAGES ]; then
      APT_PACKAGES+=("$1")
    else
      APT_NO_RECOMMENDS_PACKAGES+=("$1")
    fi
    shift
  done
  [ "$#" -eq 0 ] || shift
  for package in "$@"; do
    case " ${PACMAN_PACKAGES[*]} " in
    *" $package "*) ;;
    *) PACMAN_PACKAGES+=("$package") ;;
    esac
  done
}

# /etc/os-release decides which package manager is the system's, not the mere
# presence of pacman on a Debian machine (or apt on an Arch one).
if [ -r /etc/os-release ]; then
  # shellcheck source=/dev/null
  . /etc/os-release
fi
case " ${ID:-} ${ID_LIKE:-} " in
*arch* | *manjaro* | *artix*) PACKAGE_MANAGER=pacman ;;
*debian* | *ubuntu*) PACKAGE_MANAGER=apt ;;
*)
  echo "install-packages.sh: Ubuntu/Debian (apt) or Arch Linux (pacman) only, not ${ID:-unknown}" >&2
  exit 1
  ;;
esac

add_packages \
  build-essential cmake ninja-build pkg-config git curl zip unzip tar rsync ccache \
  autoconf autoconf-archive automake libtool python3-venv \
  -- \
  base-devel cmake ninja pkgconf git curl zip unzip tar rsync ccache \
  autoconf autoconf-archive automake libtool python

# X11 and OpenGL headers the Qt build and the hidden-display UI tests need.
# On Arch, mesa and libglvnd carry the GL/EGL headers, libxcb carries the core
# XCB extensions, and the xcb-util-* packages carry the helpers.
add_packages \
  libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxext-dev libxi-dev libxrandr-dev \
  libxcursor-dev libxinerama-dev libxkbcommon-dev libxkbcommon-x11-0 libxcb-cursor0 \
  libxcb-icccm4 libxcb-image0 libxcb-keysyms1 libxcb-render-util0 libxcb-xinerama0 \
  libxcb-xkb1 libxcb-shape0 libxcb-randr0 libfontconfig1-dev libfreetype-dev libdbus-1-3 \
  -- \
  mesa libglvnd libx11 libxext libxi libxrandr libxcursor libxinerama \
  libxkbcommon libxkbcommon-x11 xcb-util-cursor xcb-util-wm xcb-util-image \
  xcb-util-keysyms xcb-util-renderutil libxcb fontconfig freetype2 dbus

# The hidden-display UI tests take their screenshots with xwd (apt's
# x11-apps, Arch's xorg-xwd).
add_packages mesa-utils gdb xdotool xvfb x11-apps librsvg2-bin imagemagick \
  -- mesa-utils gdb xdotool xorg-server-xvfb xorg-xwd librsvg imagemagick

# The MQTT broker of the live updates' tests (mitcad#89), a test tool: each
# test starts its own on free ports, so the system service is not needed.
# Arch's mosquitto package includes the clients (mosquitto_pub, mosquitto_sub).
add_packages mosquitto mosquitto-clients -- mosquitto

# Weston (MIT), a test tool: tools/ui-sketch-idle-memory-wayland-test.sh
# starts a headless compositor of its own for native Wayland (mitcad#2489);
# without it that test notes so and passes.
add_packages weston -- weston

# pdftotext (poppler), a test tool: tools/ui-shortcut-sequences-test.sh reads
# the shortcut overview's PDFs with it (mitcad#2096). Arch's poppler package
# carries the command-line utilities.
add_packages --no-recommends poppler-utils -- poppler

# The live updates' keychain (mitcad#89, cmake/Keychain.cmake): libsecret's
# headers for building QtKeychain (the library itself is loaded at run time,
# when the system has it); GNOME's keyring as a Secret Service for
# tools/ui-live-test.sh, a test tool started by the test in a D-Bus session
# of its own.
add_packages --no-recommends libsecret-1-dev gnome-keyring -- libsecret gnome-keyring

# The Chromium Embedded Framework (Insert > Component from Web's web browser
# component, mitcad#1579): the system libraries CEF's libcef loads, for the
# build's tests (every desktop with a browser has them). Arch's at-spi2-core
# provides both ATK libraries, and mesa provides libgbm.
add_packages --no-recommends \
  libnss3 libnspr4 libatk1.0-0t64 libatk-bridge2.0-0t64 libcups2t64 libxcomposite1 libxdamage1 \
  libxfixes3 libxrandr2 libxtst6 libxshmfence1 libgbm1 libdrm2 libpango-1.0-0 libcairo2 libasound2t64 \
  -- \
  nss nspr at-spi2-core libcups libxcomposite libxdamage libxfixes libxrandr libxtst \
  libxshmfence mesa libdrm pango cairo alsa-lib

# The broker's system service must not stay enabled or running: the tests
# start their own brokers. A failing install below would skip that under
# set -e, so an EXIT trap disables it and exits with the status the failure
# had, not the cleanup's.
disable_mosquitto() {
  local status=$?
  systemctl disable --now mosquitto 2>/dev/null || true
  exit "$status"
}
trap disable_mosquitto EXIT

case "$PACKAGE_MANAGER" in
apt)
  apt-get update -qq
  apt-get install -y -qq "${APT_PACKAGES[@]}"
  if [ "${#APT_NO_RECOMMENDS_PACKAGES[@]}" -gt 0 ]; then
    apt-get install -y -qq --no-install-recommends "${APT_NO_RECOMMENDS_PACKAGES[@]}"
  fi
  ;;
pacman)
  # -Syu is also a full system upgrade: it syncs and upgrades every installed
  # package, which the apt path never does. --needed skips what is installed;
  # --noconfirm selects every member of the base-devel group without
  # prompting.
  pacman -Syu --noconfirm --needed "${PACMAN_PACKAGES[@]}"
  ;;
esac

echo "System packages installed."
