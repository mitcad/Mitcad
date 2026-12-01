#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Installs mold (MIT), the linker of the crates' test builds on Linux
# (mitcad#2844), into ~/.local/opt/mold-<version>-<arch>-linux with
# ~/.local/opt/mold linking to it; core/CMakeLists.txt finds
# ~/.local/opt/mold/bin/ld.mold at the next configure (a mold on PATH, such
# as the distribution's package, is found as well). The release archive is
# pinned in versions.sh (MOLD_VERSION and its SHA-256 digests) and checked
# against the digest GitHub publishes for it. A build tool only: nothing of
# it is linked into or shipped with MitCad. An installed version other than
# the pinned one stays in its folder; the link then names the pinned one.
# The compiler rustc links through takes -fuse-ld=mold from GCC 12.1 (Ubuntu
# 24.04 has GCC 13) or from Clang.
#
# Run as the developer, not as root; setup-user.sh runs it, in the WSL
# distro and in the Linux build root (build-root.sh setup) alike, and it
# can run alone to add mold to an environment set up before it.
#
# Usage: tools/dev-env/install-mold.sh
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/dev-env/versions.sh
. "$SCRIPT_DIR/versions.sh"

if [ "$(id -u)" = 0 ]; then
  echo "Run as the developer user, not root." >&2
  exit 1
fi

case "$(uname -m)" in
  x86_64) ARCH=x86_64 SHA256=$MOLD_LINUX_X86_64_SHA256 ;;
  aarch64) ARCH=aarch64 SHA256=$MOLD_LINUX_AARCH64_SHA256 ;;
  *)
    echo "install-mold.sh: Linux on x86-64 or aarch64 only, not $(uname -m)" >&2
    exit 1
    ;;
esac

OPT=$HOME/.local/opt
NAME=mold-$MOLD_VERSION-$ARCH-linux
echo "== mold $MOLD_VERSION"
case "$("$OPT/$NAME/bin/mold" --version 2> /dev/null || true)" in
  "mold $MOLD_VERSION "*) ;;
  *)
    mkdir -p "$OPT"
    work=$(mktemp -d "$OPT/.mold-XXXXXX")
    trap 'rm -rf -- "${work:?}"' EXIT
    curl -sSfL -o "$work/$NAME.tar.gz" \
      "https://github.com/rui314/mold/releases/download/v$MOLD_VERSION/$NAME.tar.gz"
    echo "$SHA256  $work/$NAME.tar.gz" | sha256sum -c --quiet
    tar -xzf "$work/$NAME.tar.gz" -C "$work"
    # A folder of this name that does not run as this version is a broken
    # install; the unpacked one replaces it (same file system: one rename).
    rm -rf -- "${OPT:?}/$NAME"
    mv -T "$work/$NAME" "$OPT/$NAME"
    ;;
esac
ln -sfn "$NAME" "$OPT/mold"
"$OPT/mold/bin/mold" --version
