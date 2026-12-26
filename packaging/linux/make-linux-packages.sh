#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# MitCad's Linux system packages, a prototype (mitcad#5282,
# docs/linux-packages.md): a .deb for Debian and Ubuntu and an .rpm for
# Fedora and openSUSE, made from the AppDir that the AppImage was made from
# (packaging/linux/make-appimage.sh), so there is no second application build
# and the packages hold exactly the AppImage's files:
#   1. Snapshot: the AppDir's usr folder is copied as hard links (seconds; a
#      plain copy where the output is on another file system) into the
#      package root as /opt/mitcad. From then on the AppDir is free: a new
#      appimage run removes and remakes it without touching the packages.
#      The system's places get the desktop integration: /usr/bin/mitcad,
#      mitcad-cli and mitcad-thumbnailer (links into /opt/mitcad/bin), the
#      desktop file, the icons, the MIME types and the thumbnailer entry
#      (the files the AppImage writes per user, app/framework/DesktopEntry.cpp,
#      which does nothing outside an AppImage), and the licence in
#      /usr/share/doc/mitcad.
#   2. The system libraries the files need: every ELF file's NEEDED
#      libraries and symbol versions that the payload does not hold itself
#      (glibc, libstdc++, X11 and xcb, OpenGL and EGL, Wayland, fontconfig,
#      FreeType, GLib, libcups: what make-appimage.sh leaves to the system).
#      The GPU drivers' libraries (CUDA, HIP), which only Open Image
#      Denoise's GPU modules need and which load only where a driver is
#      installed, are no dependency.
#   3. The .deb (dpkg-deb, zstd): its Depends from dpkg-shlibdeps on the
#      build machine (Ubuntu 24.04, the release's build base), with the
#      package names and minimum versions that Debian 13 and Ubuntu 24.04
#      and newer share.
#   4. The .rpm (rpmbuild, zstd): Requires on the libraries themselves
#      (libGL.so.1()(64bit), libc.so.6(GLIBC_2.38)(64bit), ...), the names
#      Fedora and openSUSE both provide, so one package serves both; no
#      automatic Provides of the bundled libraries (Qt, OCCT, OpenSSL, ...),
#      which would offer them to other packages.
# The desktop, MIME and icon caches are made again by the systems' triggers
# (dpkg's of shared-mime-info, desktop-file-utils and hicolor-icon-theme;
# the RPM scriptlets below run the same tools where they are installed).
# Upgrades and removal are the package manager's; MitCad's update check
# announces new releases only (app/update/UpdateInstaller.cpp: "not an
# AppImage (a development build or a system package)").
#
# Each step's time goes into <out>/linux-packages-timings.tsv (step, seconds)
# and the end state into <out>/linux-packages.status: "running", "done
# <seconds>" or "failed <step>". With --background the script returns after
# the snapshot (step 1) and makes the packages in the background (log in
# <out>/linux-packages.log): the AppImage is ready by then, and the release
# goes on; `--wait <out>` waits for the background run and fails when it
# failed, when it was killed before it wrote its end state (its pid is in
# <out>/linux-packages.pid; a run started inside a service scope that ends
# with its command is killed with it, mitcad#5340) or when it has not ended
# within the seconds given (default 1800).
#
# Usage: packaging/linux/make-linux-packages.sh [--deb] [--rpm] [--background]
#          --version <MitCad version> [--release <n>] <AppDir> <out dir>
#        packaging/linux/make-linux-packages.sh --wait <out dir> [<seconds>]
#   --deb, --rpm: only that format (default both); --release: the package
#   release (default 1), raised for a package of the same MitCad version.
# Tools: dpkg-deb and dpkg-shlibdeps (dpkg-dev) for the .deb, rpmbuild (the
# rpm package of Ubuntu) for the .rpm, readelf (binutils), zstd.
set -euo pipefail

usage() {
  echo "usage: make-linux-packages.sh [--deb] [--rpm] [--background] --version <version> [--release <n>] <AppDir> <out dir>" >&2
  echo "       make-linux-packages.sh --wait <out dir> [<seconds>]" >&2
  exit 2
}
# seconds_since <start>: the seconds since date +%s.%N gave <start>.
seconds_since() { awk -v a="$1" -v b="$(date +%s.%N)" 'BEGIN { printf "%.1f", b - a }'; }

if [ "${1:-}" = --wait ]; then
  OUT=${2:?usage: make-linux-packages.sh --wait <out dir> [<seconds>]}
  LIMIT=${3:-1800}
  [[ $LIMIT =~ ^[0-9]+$ ]] || { echo "--wait takes the seconds to wait as a number, got: $LIMIT" >&2; exit 2; }
  waited=0
  while :; do
    state=$(cat "$OUT/linux-packages.status" 2> /dev/null || echo missing)
    case $state in
      done*) echo "Linux packages: $state"; exit 0 ;;
      failed*) echo "Linux packages: $state (log $OUT/linux-packages.log)" >&2; exit 1 ;;
      missing) echo "Linux packages: no run in $OUT" >&2; exit 1 ;;
    esac
    # The background run is gone without writing its end state: it was
    # killed (for example with the process group or the service scope of
    # the command that started it). Read the state once more, as the run
    # may have ended between the two reads.
    pid=$(cat "$OUT/linux-packages.pid" 2> /dev/null || true)
    if [ -n "$pid" ] && ! kill -0 "$pid" 2> /dev/null; then
      state=$(cat "$OUT/linux-packages.status" 2> /dev/null || echo missing)
      case $state in
        done* | failed* | missing) continue ;;
      esac
      echo "Linux packages: the background run stopped at '$state' without finishing (log $OUT/linux-packages.log)" >&2
      exit 1
    fi
    if [ "$waited" -ge "$LIMIT" ]; then
      echo "Linux packages: still '$state' after $LIMIT s (log $OUT/linux-packages.log)" >&2
      exit 1
    fi
    sleep 5
    waited=$((waited + 5))
  done
fi

DEB=0
RPM=0
BACKGROUND=0
VERSION=""
RELEASE=1
args=()
while [ $# -gt 0 ]; do
  case $1 in
    --deb) DEB=1 ;;
    --rpm) RPM=1 ;;
    --background) BACKGROUND=1 ;;
    --version) VERSION=${2:?--version needs a value}; shift ;;
    --release) RELEASE=${2:?--release needs a value}; shift ;;
    -*) usage ;;
    *) args+=("$1") ;;
  esac
  shift
done
[ ${#args[@]} = 2 ] || usage
[ -n "$VERSION" ] || usage
[[ $RELEASE =~ ^[0-9]+$ ]] || { echo "--release is a number, got: $RELEASE" >&2; exit 2; }
if [ "$DEB" = 0 ] && [ "$RPM" = 0 ]; then
  DEB=1
  RPM=1
fi
APPDIR=$(readlink -f "${args[0]}")
mkdir -p "${args[1]}"
OUT=$(readlink -f "${args[1]}")
WORK=$OUT/work
ROOT=$WORK/root
PREFIX=/opt/mitcad
TIMINGS=$OUT/linux-packages-timings.tsv
STATUS=$OUT/linux-packages.status
SUMMARY="Parametric 3D CAD with a design history"
HOMEPAGE=https://github.com/mitcad/Mitcad
MAINTAINER="MitCad developers <devs@mitcad.org>"
# The GPU drivers' libraries (make-appimage.sh's exclusions), never a
# dependency: Open Image Denoise's GPU modules load where a driver is.
OPTIONAL_LIBRARIES='^(libcuda\.so|libamdhip64\.so)'

[ -x "$APPDIR/usr/bin/mitcad" ] || { echo "no usr/bin/mitcad in $APPDIR: make the AppImage first (--target appimage)" >&2; exit 1; }
# linuxdeploy's AppRun hooks would set up the environment before MitCad
# starts; the package starts MitCad directly, so an AppDir with hooks needs
# them carried over first.
[ ! -e "$APPDIR/apprun-hooks" ] || { echo "$APPDIR has AppRun hooks, which the system packages do not run" >&2; exit 1; }

case $(uname -m) in
  x86_64) deb_arch=amd64 rpm_arch=x86_64 ;;
  aarch64 | arm64) deb_arch=arm64 rpm_arch=aarch64 ;;
  *) echo "no package architecture for $(uname -m)" >&2; exit 1 ;;
esac
# MitCad's semantic version in the packages' terms: a pre-release part
# (0.3.0-beta.1) sorts before its release with a tilde in both (0.3.0~beta.1).
pkg_version=${VERSION/-/\~}
[[ $pkg_version =~ ^[0-9][0-9A-Za-z.+~]*$ ]] || { echo "the version $VERSION has characters a package version cannot have" >&2; exit 1; }

# step name command...: a timed step, its seconds in the timings file. The
# command runs in a subshell with errexit of its own (a function called
# where errexit is ignored, as on the left of ||, would run on after a
# failure); a failure ends the script.
step() {
  local name=$1 start rc
  shift
  start=$(date +%s.%N)
  echo "running $name" > "$STATUS"
  echo "== $name"
  set +e
  (set -e; "$@")
  rc=$?
  set -e
  if [ "$rc" != 0 ]; then
    echo "failed $name" > "$STATUS"
    echo "   $name failed" >&2
    exit 1
  fi
  printf '%s\t%s\n' "$name" "$(seconds_since "$start")" | tee -a "$TIMINGS" | sed 's/^/   /'
}

is_elf() { [ "$(head -c 4 "$1" | od -An -c | tr -d ' ')" = '177ELF' ]; }

# --- 1. Snapshot -----------------------------------------------------------

snapshot() {
  rm -rf "$WORK"
  mkdir -p "$ROOT/opt" "$ROOT/usr/bin" "$ROOT/usr/share/doc/mitcad"
  cp -al "$APPDIR/usr" "$ROOT$PREFIX" 2> /dev/null || {
    rm -rf "$ROOT$PREFIX"
    cp -a "$APPDIR/usr" "$ROOT$PREFIX"
  }
  # Installed files are writable by root alone (the build's folders are
  # group-writable; the hard links share the mode with the AppDir's files,
  # which the finished AppImage no longer needs writable).
  chmod -R go-w "$ROOT"
  local program share=$ROOT$PREFIX/share
  for program in mitcad mitcad-cli mitcad-thumbnailer; do
    [ -x "$ROOT$PREFIX/bin/$program" ] || { echo "no bin/$program in $APPDIR/usr" >&2; return 1; }
    ln -s "$PREFIX/bin/$program" "$ROOT/usr/bin/$program"
  done
  # The desktop integration in the system's places (cmake/AppImage.cmake's
  # install rules put each file into usr/share).
  local file
  for file in applications/mitcad.desktop mime/packages/mitcad.xml thumbnailers/mitcad.thumbnailer; do
    [ -f "$share/$file" ] || { echo "no share/$file in $APPDIR/usr" >&2; return 1; }
    install -D -m 644 "$share/$file" "$ROOT/usr/share/$file"
  done
  local icon
  for icon in "$share"/icons/hicolor/*/apps/mitcad.png; do
    install -D -m 644 "$icon" "$ROOT/usr/share/${icon#"$share"/}"
  done
  install -m 644 "$share/doc/mitcad/LICENSE" "$ROOT/usr/share/doc/mitcad/copyright"
  printf '%s\n' "MitCad's own licence; the licences of what it bundles are in $PREFIX/share/doc/mitcad." \
    > "$ROOT/usr/share/doc/mitcad/README"
}

# --- 2. The system libraries ------------------------------------------------

# Every ELF file of the payload (elf-files.txt), the libraries it holds
# itself (provided.txt: file names and SONAMEs) and, of the others, the
# NEEDED libraries (needed.txt) and symbol versions (versions.txt:
# "<library> <version>").
scan() {
  local file name dynamic needed
  : > "$WORK/elf-files.txt"
  : > "$WORK/provided.raw"
  : > "$WORK/needed.raw"
  : > "$WORK/versions.raw"
  : > "$WORK/optional-files.txt"
  while IFS= read -r -d '' file; do
    name=$(basename "$file")
    case $name in *.so | *.so.*) echo "$name" >> "$WORK/provided.raw" ;; esac
    [ -f "$file" ] && [ ! -L "$file" ] && is_elf "$file" || continue
    dynamic=$(readelf -d "$file")
    sed -n 's/.*(SONAME).*\[\(.*\)\]$/\1/p' <<< "$dynamic" >> "$WORK/provided.raw"
    needed=$(sed -n 's/.*(NEEDED).*\[\(.*\)\]$/\1/p' <<< "$dynamic")
    if grep -qE "$OPTIONAL_LIBRARIES" <<< "$needed"; then
      echo "$file" >> "$WORK/optional-files.txt"
    else
      echo "$file" >> "$WORK/elf-files.txt"
    fi
    [ -z "$needed" ] || echo "$needed" >> "$WORK/needed.raw"
    # The version needs section: "File: libc.so.6" lines, then their
    # "Name: GLIBC_2.34" lines.
    readelf -V "$file" | awk '/File: / { for (i = 1; i <= NF; i++) if ($i == "File:") lib = $(i + 1) }
      /Name: / && lib != "" { for (i = 1; i <= NF; i++) if ($i == "Name:") print lib, $(i + 1) }
      /^Version (symbols|definition) section/ { lib = "" }' >> "$WORK/versions.raw"
  done < <(find "$ROOT$PREFIX" \( -type f -o -type l \) -print0)
  sort -u "$WORK/provided.raw" > "$WORK/provided.txt"
  sort -u "$WORK/needed.raw" | grep -vxFf "$WORK/provided.txt" | grep -vE "$OPTIONAL_LIBRARIES" > "$WORK/needed.txt" || true
  sort -u "$WORK/versions.raw" | grep -v ' GLIBC_PRIVATE$' |
    awk 'NR == FNR { keep[$0] = 1; next } ($1 in keep)' "$WORK/needed.txt" - > "$WORK/versions.txt" || true
  [ -s "$WORK/needed.txt" ] || { echo "no system library needed: the scan read nothing" >&2; return 1; }
  echo "   $(wc -l < "$WORK/elf-files.txt") ELF files, $(wc -l < "$WORK/needed.txt") system libraries:" \
    "$(tr '\n' ' ' < "$WORK/needed.txt")"
}

# --- 3. The .deb ---------------------------------------------------------------

make_deb() {
  local meta=$WORK/deb-meta depends lib_dirs=() dir files=()
  mkdir -p "$meta/debian" "$ROOT/DEBIAN"
  chmod 755 "$ROOT/DEBIAN"
  printf 'Source: mitcad\n\nPackage: mitcad\nArchitecture: any\n' > "$meta/debian/control"
  # The payload's own library folders, so that dpkg-shlibdeps takes their
  # libraries as private ones (no package, no dependency).
  while IFS= read -r dir; do
    lib_dirs+=("-l$dir")
  done < <(sed -n 's|/[^/]*$||p' "$WORK/elf-files.txt" | sort -u)
  # One run for all files (one shlibs:Depends line).
  mapfile -t files < "$WORK/elf-files.txt"
  depends=$(cd "$meta" && dpkg-shlibdeps -O --ignore-missing-info "${lib_dirs[@]}" "${files[@]}" \
    2> "$WORK/dpkg-shlibdeps.log" | sed -n 's/^shlibs:Depends=//p') ||
    { echo "dpkg-shlibdeps failed:" >&2; tail -20 "$WORK/dpkg-shlibdeps.log" >&2; return 1; }
  [ -n "$depends" ] || { echo "dpkg-shlibdeps found no dependency (log $WORK/dpkg-shlibdeps.log)" >&2; return 1; }
  cat > "$ROOT/DEBIAN/control" << EOF
Package: mitcad
Version: $pkg_version-$RELEASE
Architecture: $deb_arch
Maintainer: $MAINTAINER
Installed-Size: $(du -sk --exclude=DEBIAN "$ROOT" | cut -f1)
Depends: $depends
Section: graphics
Priority: optional
Homepage: $HOMEPAGE
Description: $SUMMARY
 MitCad is a parametric desktop CAD application: sketches, features and
 assemblies with a design history. The package holds the files of MitCad's
 AppImage in $PREFIX, with Qt and OCCT bundled.
EOF
  local deb=$OUT/mitcad_${pkg_version}-${RELEASE}_$deb_arch.deb
  dpkg-deb --root-owner-group -Zzstd -z3 --build "$ROOT" "$deb.part" > /dev/null
  mv -f "$deb.part" "$deb"
  rm -rf "$ROOT/DEBIAN"
  echo "   made $deb ($(du -h "$deb" | cut -f1))"
}

# --- 4. The .rpm -----------------------------------------------------------------

make_rpm() {
  local top=$WORK/rpm spec=$WORK/rpm/mitcad.spec lib version
  mkdir -p "$top/out"
  {
    cat << EOF
Name: mitcad
Version: $pkg_version
Release: $RELEASE
Summary: $SUMMARY
License: MIT; bundled libraries under their own licences ($PREFIX/share/doc/mitcad)
URL: $HOMEPAGE
Packager: $MAINTAINER
AutoReqProv: no
EOF
    while IFS= read -r lib; do
      echo "Requires: $lib()(64bit)"
    done < "$WORK/needed.txt"
    while read -r lib version; do
      echo "Requires: $lib($version)(64bit)"
    done < "$WORK/versions.txt"
    cat << EOF

%description
MitCad is a parametric desktop CAD application: sketches, features and
assemblies with a design history. The package holds the files of MitCad's
AppImage in $PREFIX, with Qt and OCCT bundled.

%install
mkdir -p %{buildroot}
cp -al "$ROOT"/. %{buildroot}/ 2> /dev/null || cp -a "$ROOT"/. %{buildroot}/

%post
command -v update-mime-database > /dev/null && update-mime-database /usr/share/mime || :
command -v update-desktop-database > /dev/null && update-desktop-database -q /usr/share/applications || :

%postun
command -v update-mime-database > /dev/null && update-mime-database /usr/share/mime || :
command -v update-desktop-database > /dev/null && update-desktop-database -q /usr/share/applications || :

%files
%defattr(-,root,root,-)
$PREFIX
/usr/bin/mitcad
/usr/bin/mitcad-cli
/usr/bin/mitcad-thumbnailer
/usr/share/applications/mitcad.desktop
/usr/share/icons/hicolor/*/apps/mitcad.png
/usr/share/mime/packages/mitcad.xml
/usr/share/thumbnailers/mitcad.thumbnailer
/usr/share/doc/mitcad
EOF
  } > "$spec"
  # The payload is the AppImage's, stripped and finished: none of rpmbuild's
  # post-install steps (strip, debug information, build-id links,
  # byte-compiling) runs on it.
  # The build machine's name stays out of the package.
  rpmbuild -bb --nodeps --target "$rpm_arch" \
    --define "_buildhost mitcad.org" --define "_topdir $top" --define "_rpmdir $top/out" \
    --define "_build_id_links none" --define "debug_package %{nil}" \
    --define "__os_install_post %{nil}" --define "_binary_payload w3T0.zstdio" \
    "$spec" > "$WORK/rpmbuild.log" 2>&1 ||
    { echo "rpmbuild failed:" >&2; tail -20 "$WORK/rpmbuild.log" >&2; return 1; }
  local rpm=$OUT/mitcad-$pkg_version-$RELEASE.$rpm_arch.rpm
  mv -f "$top/out/$rpm_arch/$(basename "$rpm")" "$rpm"
  echo "   made $rpm ($(du -h "$rpm" | cut -f1))"
}

# --- The run ---------------------------------------------------------------------

[ "$DEB" = 0 ] || command -v dpkg-shlibdeps > /dev/null || { echo "no dpkg-shlibdeps (dpkg-dev) for the .deb" >&2; exit 1; }
[ "$RPM" = 0 ] || command -v rpmbuild > /dev/null || { echo "no rpmbuild (the rpm package) for the .rpm" >&2; exit 1; }
: > "$TIMINGS"
# The process that writes the status (--wait checks that it still lives):
# this script, and with --background the background run below.
echo "$$" > "$OUT/linux-packages.pid"
started=$(date +%s.%N)
step snapshot snapshot

packages() {
  step scan scan
  if [ "$DEB" = 1 ]; then
    step deb make_deb
  fi
  if [ "$RPM" = 1 ]; then
    step rpm make_rpm
  fi
  local total
  total=$(seconds_since "$started")
  printf 'total\t%s\n' "$total" >> "$TIMINGS"
  echo "done $total" > "$STATUS"
  echo "Linux packages made in $total s ($TIMINGS)"
}

if [ "$BACKGROUND" = 1 ]; then
  packages > "$OUT/linux-packages.log" 2>&1 < /dev/null &
  echo "$!" > "$OUT/linux-packages.pid"
  echo "Linux packages: the AppDir is copied; the packages are made in the background (pid $!, log $OUT/linux-packages.log)"
  exit 0
fi
packages
