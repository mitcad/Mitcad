#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Builds a checkout's vcpkg ports, OCCT's port chain above all, into vcpkg's
# binary cache before a configure needs them (mitcad#4806;
# docs/development.md, "Building a port chain before the check").
#
#   tools/port-prebuild.sh [--preset NAME] [--draw] [--no-wait] <checkout>
#
# It runs the checkout's own configure with the preset (default dev, the
# check's), stopped after vcpkg's manifest install (MITCAD_VCPKG_PORTS_ONLY,
# CMakeLists.txt). vcpkg keys a package by its ABI hash: every file of the
# port folder (each patch, the portfile), the dependencies' hashes, the
# triplet with the compiler's hash, CMake's version and vcpkg's own scripts.
# A package built here is therefore the one a later configure of the same
# port chain with the same toolchain restores instead of building OCCT
# (about 10 s instead of about 4 min); a chain or toolchain that differs in
# anything has another hash and builds in that configure as before. Nothing
# here can hand a configure a package of another chain.
#
# A configure must run in the environment the check runs in (the same
# compiler and vcpkg root; the preset names the root), or its hashes differ
# and the prebuilt package is simply not used.
#
# Its own vcpkg folders, so that it never builds in the folders of a
# configure running at the same time (vcpkg's buildtrees and packages under
# its root are shared by every checkout):
#   $MITCAD_PORT_PREBUILD_DIR (default ~/.cache/mitcad/port-prebuild)
#     installed/   the ports installed (kept: a later run installs only what
#                  changed), buildtrees/, packages/   vcpkg's work folders
#     lock         one prebuild at a time on the machine (flock(1); where
#                  there is no flock, as on macOS, the folder lock.d)
#   <checkout>/build/port-prebuild/   the CMake folder and port-prebuild.log
#                (build/port-prebuild-draw/ with --draw)
# ccache's base folder is that folder, so the port builds' compiles have the
# same relative paths as under vcpkg's root and share the compiler cache.
#
#   --preset NAME  the configure preset (default dev)
#   --draw         the port with OCCT's test program DRAWEXE, for a build
#                  configured with MITCAD_OCCT_DRAW=ON (mitcad#7077): its
#                  package has another hash than the one without. Not needed
#                  when the preset itself turns MITCAD_OCCT_DRAW on.
#   --no-wait      exit 3 at once when another prebuild runs
#
# Exit status: 0 the ports are in the binary cache (built now, restored or
# installed already; the line printed says which for OCCT), 1 the configure
# failed (the end of the log is printed), 2 wrong use, 3 busy (--no-wait).
set -euo pipefail

usage() {
  sed -n '3,/^set -euo/{/^#/s/^# \{0,1\}//p;}' "$0" >&2
  exit 2
}

preset=dev
draw=0
wait=1
tree=""
while [ $# -gt 0 ]; do
  case $1 in
    --preset)
      [ $# -ge 2 ] || usage
      preset=$2
      shift 2
      ;;
    --draw)
      draw=1
      shift
      ;;
    --no-wait)
      wait=0
      shift
      ;;
    -h | --help) usage ;;
    -*) usage ;;
    *)
      [ -z "$tree" ] || usage
      tree=$1
      shift
      ;;
  esac
done
[ -n "$tree" ] || usage
tree=$(cd "$tree" && pwd) || exit 2
if [ ! -f "$tree/CMakeLists.txt" ] || [ ! -f "$tree/vcpkg.json" ]; then
  echo "port-prebuild: $tree is not a MitCad checkout (no CMakeLists.txt and vcpkg.json)" >&2
  exit 2
fi
if ! grep -q 'MITCAD_VCPKG_PORTS_ONLY' "$tree/CMakeLists.txt"; then
  echo "port-prebuild: $tree's CMakeLists.txt has no MITCAD_VCPKG_PORTS_ONLY (a checkout before mitcad#4806)" >&2
  exit 2
fi

# With --draw a CMake folder of its own: the option would stay in the other
# one's cache and turn the feature on in the next prebuild without --draw.
name=port-prebuild
options=()
if [ "$draw" = 1 ]; then
  if ! grep -q 'MITCAD_OCCT_DRAW' "$tree/CMakeLists.txt"; then
    echo "port-prebuild: $tree's CMakeLists.txt has no MITCAD_OCCT_DRAW (a checkout before mitcad#7077)" >&2
    exit 2
  fi
  name=port-prebuild-draw
  options+=(-DMITCAD_OCCT_DRAW=ON)
fi

dir=${MITCAD_PORT_PREBUILD_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mitcad/port-prebuild}
mkdir -p "$dir/installed" "$dir/buildtrees" "$dir/packages"
busy() {
  echo "port-prebuild: another prebuild runs ($1)"
  exit 3
}
# The lock: flock(1) on $dir/lock where there is one (Linux; the kernel frees
# it when its holder dies). Without flock (macOS) the folder $dir/lock.d,
# made with mkdir, which is atomic, and holding its holder's process id: this
# script removes it when it exits, and a later prebuild takes it over when
# that process is gone (a prebuild killed outright).
# MITCAD_PORT_PREBUILD_LOCK=mkdir takes the folder where flock exists too
# (the self-test checks both kinds there).
lock_kind=${MITCAD_PORT_PREBUILD_LOCK:-}
if [ -z "$lock_kind" ]; then
  if command -v flock > /dev/null 2>&1; then lock_kind=flock; else lock_kind=mkdir; fi
fi
if [ "$lock_kind" = flock ]; then
  exec 9> "$dir/lock"
  if [ "$wait" = 1 ]; then
    flock 9
  elif ! flock -n 9; then
    busy "$dir/lock"
  fi
else
  lockdir=$dir/lock.d
  # take_lock: 0 when this script holds the folder now, 1 when a prebuild
  # that still runs holds it.
  take_lock() {
    local holder
    if ! mkdir "$lockdir" 2> /dev/null; then
      # No pid file: its holder has only just made the folder, or died
      # before writing it (gone when that was over a minute ago).
      holder=$(cat "$lockdir/pid" 2> /dev/null || true)
      if [ -z "$holder" ]; then
        [ -n "$(find "$lockdir" -maxdepth 0 -mmin +1 2> /dev/null)" ] || return 1
        holder=unknown
      elif kill -0 "$holder" 2> /dev/null; then
        return 1
      fi
      echo "port-prebuild: taking over the lock of a prebuild that is gone (process $holder)"
      rm -rf "$lockdir"
      mkdir "$lockdir" 2> /dev/null || return 1
    fi
    echo $$ > "$lockdir/pid"
    trap 'rm -rf "$lockdir"' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    return 0
  }
  until take_lock; do
    [ "$wait" = 1 ] || busy "$lockdir"
    sleep 1
  done
fi

build=$tree/build/$name
mkdir -p "$build"
log=$build/port-prebuild.log
export CCACHE_BASEDIR=$dir
start=$(date +%s)
echo "port-prebuild: $tree, preset $preset (log $log)"
if ! (cd "$tree" && cmake --preset "$preset" -B "$build" \
  -DMITCAD_VCPKG_PORTS_ONLY=ON ${options[@]+"${options[@]}"} \
  "-DVCPKG_INSTALLED_DIR=$dir/installed" \
  "-DVCPKG_INSTALL_OPTIONS=--x-buildtrees-root=$dir/buildtrees;--x-packages-root=$dir/packages") \
  > "$log" 2>&1 9>&-; then
  tail -n 40 "$log"
  echo "port-prebuild: the configure failed after $(($(date +%s) - start)) s (log $log)"
  exit 1
fi

# What vcpkg did with OCCT's port: "Building opencascade[...]" when it built
# it, "Installing N/M opencascade[...]" alone when it restored it from the
# binary cache, neither when the same package was installed already.
seconds=$(($(date +%s) - start))
if grep -q '^Building opencascade\[' "$log"; then
  took=$(grep -o 'Elapsed time to handle opencascade:[^ ]*: .*' "$log" | tail -n 1 | sed 's/.*: //' || true)
  echo "port-prebuild: OCCT's port chain built (${took:-?}) and stored in vcpkg's binary cache; done in $seconds s"
elif grep -q '^Installing [0-9]*/[0-9]* opencascade\[' "$log"; then
  echo "port-prebuild: OCCT's port chain was in vcpkg's binary cache already (restored); done in $seconds s"
else
  echo "port-prebuild: OCCT's port chain was installed here already (an earlier prebuild built or restored it); done in $seconds s"
fi
