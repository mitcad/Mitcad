#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# MitCad's Linux system packages (packaging/linux/make-linux-packages.sh,
# mitcad#5282, docs/linux-packages.md) as users install them:
#   1. What the newest .deb and .rpm of the folder hold (no container
#      needed): package mitcad, the AppImage's files in /opt/mitcad, the
#      links in /usr/bin, the desktop file, icons, MIME types and thumbnailer
#      entry in /usr/share, nothing else; the .deb's Depends name glibc and
#      no bundled library; the .rpm (where this machine has rpm) requires
#      libraries by their names (libc.so.6()(64bit), ...) and provides only
#      mitcad, none of its bundled libraries.
#   2. Clean systems, when podman or docker is here: a fresh container of
#      each distribution's own image (LINUX_PACKAGES_IMAGES, default below)
#      runs tools/linux-packages-clean-system.sh: install the oldest package
#      of the folder with the system's package manager, its libraries, the
#      desktop integration, mitcad-cli, MitCad's screenshot on Xvfb, the
#      upgrade to the newest package, removal. The images of
#      LINUX_PACKAGES_REFUSING (systems older than the payload's glibc) must
#      refuse the install. A table of the results at the end. The images are
#      pulled from their registries (network).
# Two packages of different releases make the upgrade step:
#   packaging/linux/make-linux-packages.sh --version X --release 1 <AppDir> <dir>
#   packaging/linux/make-linux-packages.sh --version X --release 2 <AppDir> <dir>
#
# Usage: tools/linux-packages-test.sh [--skip-stale] [--contents-only] [--engine podman|docker] <packages dir> [<built mitcad>]
#   --skip-stale (the ctest app.linux-packages): exit 77, skipped, when the
#   folder has no .deb, or its newest .deb is older than the built mitcad.
#   --contents-only (the ctest): step 1 only, no containers.
set -uo pipefail

SKIP_STALE=0
CONTENTS_ONLY=0
ENGINE=""
while [ $# -gt 0 ]; do
  case $1 in
    --skip-stale) SKIP_STALE=1 ;;
    --contents-only) CONTENTS_ONLY=1 ;;
    --engine) ENGINE=${2:?--engine podman|docker}; shift ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) break ;;
  esac
  shift
done
DIR=${1:?usage: tools/linux-packages-test.sh [--skip-stale] [--engine podman|docker] <packages dir> [<built mitcad>]}
BUILT=${2:-}
HERE=$(dirname "$(readlink -f "$0")")
# Supported releases only (mitcad#5340): a release past its end of life has
# its repositories moved away, and its test tools no longer install. Ubuntu
# 24.04 is the release's build base, 26.04 the newer one; Fedora's two
# supported releases.
IMAGES=${LINUX_PACKAGES_IMAGES:-"docker.io/library/debian:13 docker.io/library/ubuntu:24.04 docker.io/library/ubuntu:26.04 registry.fedoraproject.org/fedora:43 registry.fedoraproject.org/fedora:44 registry.opensuse.org/opensuse/leap:16.0 registry.opensuse.org/opensuse/tumbleweed"}
REFUSING=${LINUX_PACKAGES_REFUSING:-"docker.io/library/debian:12 registry.opensuse.org/opensuse/leap:15.6"}

fail() { echo "FAIL: $*" >&2; exit 1; }
newest() { find "$DIR" -maxdepth 1 -name "$1" -printf '%f\n' 2> /dev/null | sort -V | tail -1; }
oldest() { find "$DIR" -maxdepth 1 -name "$1" -printf '%f\n' 2> /dev/null | sort -V | head -1; }

DEB=$(newest 'mitcad_*.deb')
RPM=$(newest 'mitcad-*.rpm')
if [ "$SKIP_STALE" = 1 ] && { [ -z "$DEB" ] || { [ -n "$BUILT" ] && [ "$DIR/$DEB" -ot "$BUILT" ]; }; }; then
  echo "SKIP: no system packages of this build; run: cmake --build --preset dev --target linux-packages"
  exit 77
fi
[ -n "$DEB" ] || [ -n "$RPM" ] || fail "no mitcad .deb or .rpm in $DIR"

# The paths a package may hold: /opt/mitcad and these.
ALLOWED='^/(opt/mitcad(/.*)?|usr/bin/mitcad(-cli|-thumbnailer)?|usr/share/applications/mitcad\.desktop|usr/share/icons/hicolor/[0-9]+x[0-9]+/apps/mitcad\.png|usr/share/mime/packages/mitcad\.xml|usr/share/thumbnailers/mitcad\.thumbnailer|usr/share/doc/mitcad(/.*)?)$'
REQUIRED=(/opt/mitcad/bin/mitcad /opt/mitcad/bin/mitcad-cli /opt/mitcad/bin/mitcad-render /opt/mitcad/bin/qt.conf
  /usr/bin/mitcad /usr/bin/mitcad-cli /usr/bin/mitcad-thumbnailer /usr/share/applications/mitcad.desktop
  /usr/share/icons/hicolor/256x256/apps/mitcad.png /usr/share/mime/packages/mitcad.xml
  /usr/share/thumbnailers/mitcad.thumbnailer /usr/share/doc/mitcad/copyright)
# check_paths <what> <list>: the list (one absolute path a line) holds the
# required paths and nothing outside the allowed ones.
check_paths() {
  local path outside
  for path in "${REQUIRED[@]}"; do
    grep -qxF "$path" <<< "$2" || fail "the $1 has no $path"
  done
  outside=$(grep -vE "$ALLOWED" <<< "$2" | grep -vxE '/|/opt|/usr|/usr/bin|/usr/share|/usr/share/[a-z]+|/usr/share/icons/hicolor(/[0-9x]+(/apps)?)?|/usr/share/mime/packages|/usr/share/doc' | head -5)
  [ -z "$outside" ] || fail "the $1 holds files outside its places: $outside"
}

echo "--- 1. What the packages hold"
if [ -n "$DEB" ]; then
  command -v dpkg-deb > /dev/null || fail "no dpkg-deb to read $DEB"
  [ "$(dpkg-deb -f "$DIR/$DEB" Package)" = mitcad ] || fail "$DEB is not the package mitcad"
  check_paths .deb "$(dpkg-deb -c "$DIR/$DEB" | awk '{ print $6 }' | sed 's|^\.||; s|/$||; /^$/d')"
  depends=$(dpkg-deb -f "$DIR/$DEB" Depends)
  grep -q 'libc6 (>= ' <<< "$depends" || fail "the .deb's Depends names no glibc version: $depends"
  if grep -qiE 'qt6|occt|opencascade|libssl|openimagedenoise' <<< "$depends"; then
    fail "the .deb depends on a library it bundles: $depends"
  fi
  echo "ok   $DEB: $(dpkg-deb -f "$DIR/$DEB" Version), $(du -h "$DIR/$DEB" | cut -f1); Depends: $depends"
fi
if [ -n "$RPM" ]; then
  if command -v rpm > /dev/null; then
    [ "$(rpm -qp --qf '%{NAME}' "$DIR/$RPM" 2> /dev/null)" = mitcad ] || fail "$RPM is not the package mitcad"
    check_paths .rpm "$(rpm -qlp "$DIR/$RPM" 2> /dev/null)"
    requires=$(rpm -qp --requires "$DIR/$RPM" 2> /dev/null)
    grep -q '^libc\.so\.6(GLIBC_[0-9.]*)(64bit)$' <<< "$requires" || fail "the .rpm requires no glibc version"
    if grep -qE '^libQt6|^libTK|^libssl|^libOpenImageDenoise' <<< "$requires"; then
      fail "the .rpm requires a library it bundles: $(grep -E '^libQt6|^libTK|^libssl' <<< "$requires" | head -3 | tr '\n' ' ')"
    fi
    provides=$(rpm -qp --provides "$DIR/$RPM" 2> /dev/null | grep -vE '^mitcad(\(|[[:space:]]|$)')
    [ -z "$provides" ] || fail "the .rpm provides what it bundles: $(head -3 <<< "$provides" | tr '\n' ' ')"
    echo "ok   $RPM: $(du -h "$DIR/$RPM" | cut -f1); $(wc -l <<< "$requires") requirements, the newest glibc" \
      "$(grep -o 'GLIBC_[0-9.]*' <<< "$requires" | sort -V | tail -1)"
  else
    echo "note no rpm here: $RPM not read"
  fi
fi

echo "--- 2. Clean systems"
if [ "$CONTENTS_ONLY" = 1 ]; then
  echo "note --contents-only: no clean-system run"
  exit 0
fi
if [ -z "$ENGINE" ]; then
  for candidate in podman docker; do
    command -v "$candidate" > /dev/null && { ENGINE=$candidate; break; }
  done
fi
if [ -z "$ENGINE" ]; then
  echo "note no podman or docker here: no clean-system run (the packages' contents passed)"
  exit 0
fi
# version_of <package>: the MitCad version of a package file.
version_of() {
  case $1 in
    *.deb) dpkg-deb -f "$DIR/$1" Version | sed 's/-[0-9]*$//; s/~/-/' ;;
    *.rpm) sed -E 's/^mitcad-(.*)-[0-9]+\.[a-z0-9_]+\.rpm$/\1/; s/~/-/' <<< "$1" ;;
  esac
}
results=()
failed=0
# run_image <image> <expect>: one clean system.
run_image() {
  local image=$1 expect=$2 family old new log name status
  case $image in
    *debian* | *ubuntu*) family=deb old=$(oldest 'mitcad_*.deb') new=$DEB ;;
    *fedora*) family=dnf old=$(oldest 'mitcad-*.rpm') new=$RPM ;;
    *opensuse*) family=zypper old=$(oldest 'mitcad-*.rpm') new=$RPM ;;
    *) echo "no package family for $image" >&2; return 1 ;;
  esac
  name=${image##*/}
  [ -n "$new" ] || { results+=("$name	no package of its format"); return 0; }
  log=$DIR/clean-system-${name//[:\/]/-}.log
  echo "== $image ($family, $old -> $new)"
  "$ENGINE" run --rm --pull=missing -v "$(readlink -f "$DIR"):/packages:ro" \
    -v "$HERE/linux-packages-clean-system.sh:/clean-system.sh:ro" "$image" \
    bash /clean-system.sh "$family" "/packages/$old" "/packages/$new" "$(version_of "$new")" "$expect" > "$log" 2>&1
  status=$?
  grep '^RESULT\|^     ' "$log" | sed 's/^/   /'
  if [ "$status" != 0 ]; then
    failed=1
    results+=("$name	FAILED: $(grep '^RESULT .* failed' "$log" | head -1 | cut -d' ' -f2-) (log $log)")
  else
    results+=("$name	$(grep '^RESULT system' "$log" | cut -d' ' -f4-); $(grep '^RESULT ' "$log" | grep -v ' system ' | awk '{ print $2 " " $3 }' | tr '\n' ',' | sed 's/,$//; s/,/, /g')")
  fi
}
for image in $IMAGES; do
  run_image "$image" install || failed=1
done
for image in $REFUSING; do
  run_image "$image" refuse || failed=1
done
echo "--- Results"
printf '%s\n' "${results[@]}" | column -t -s $'\t'
[ "$failed" = 0 ] || fail "a clean system failed (above)"
echo "ok   every clean system"
