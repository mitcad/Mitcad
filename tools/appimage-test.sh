#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Mitcad's Linux AppImage (cmake/AppImage.cmake, mitcad#18) as a user gets
# it, on a hidden Xvfb display (ui-test-lib.sh); no host but this one is
# contacted:
#   1. What it holds: the executables, the desktop file and the icon, Qt's
#      plugins (X11, OpenGL on X11 through GLX and EGL, Wayland with its
#      shell and EGL plugins (mitcad#2031), SVG images and icons, TLS, CUPS
#      print support with the system's libcups, mitcad#1089) with a
#      qt.conf, OCCT and the licences, the built-in texture images once
#      (in usr/share/mitcad/textures, no copy built into a program,
#      mitcad#2218, mitcad#2251), which the extracted mitcad-cli reads
#      from there: with one of them changed there it lists the changed
#      image, so it read no other copy, such as the source tree's on the
#      build machine (mitcad#2358); every ELF file finds its libraries
#      inside it or in the system's library folders (ldd with an empty
#      environment), none in the build's, Qt's or vcpkg's folders, and its
#      RUNPATHs stay inside it. No ELF file has debug information
#      (mitcad#7769). Each OCCT library calls its own copies of
#      the functions it defines (tools/occt-own-functions-test.sh,
#      mitcad#2881). Static checks of what a user's system must
#      have (mitcad#789), in seconds: no ELF file (nor the AppImage's
#      runtime) needs a glibc or libstdc++ symbol version newer than
#      GLIBC_FLOOR, GLIBCXX_FLOOR and CXXABI_FLOOR, those of the oldest
#      supported system (Ubuntu 24.04), and every ELF
#      file that links Qt finds each libQt6 library inside the AppImage,
#      through its own $ORIGIN RUNPATH and in ldd's view, never a system's
#      Qt. Prints the newest glibc version it needs. OpenSSL (mitcad#954):
#      libssl.so.3 and libcrypto.so.3 are both bundled or both absent, and
#      no file names a library folder of the build machine (vcpkg's install
#      trees, the render libraries' prefix, the built executables'
#      RUNPATHs), as OpenSSL's ENGINESDIR and MODULESDIR did. GLib's
#      libraries, libcups and Wayland's client libraries are the system's
#      (mitcad#1654, mitcad#1089, mitcad#2031): none of them in usr/lib.
#   2. Copied into a folder of its own and started with an empty
#      environment (env -i; PATH /usr/bin:/bin, and update checks off):
#      --version, --chat-references (it reads WebP and PDF files: Qt's
#      WebP plugin and Qt PDF deployed, mitcad#5480), then the demo
#      block's screenshot (--screenshot), while
#      every library the running Mitcad has loaded (/proc/<pid>/maps) is
#      the AppImage's or the system's, and its desktop file (Exec the
#      AppImage) and icons are in the user's data folder.
#   2b. The render worker mitcad-render: its libraries and their
#      licences are in it, mitcad links none of them, and View > Rendered
#      renders the demo block with them (on the GPU, with the AppImage's
#      kernels, when the worker has a CUDA device; mitcad#50). A release
#      build (mitcad#202: configured with MITCAD_RENDER_REQUIRED_DEVICES
#      naming CUDA, or --require-cuda) fails without the CUDA and HIP
#      kernels, the libraries of the oneAPI device and their licences, and
#      unless the worker lists CUDA, HIP and ONEAPI among its GPU types
#      (mitcad#7165), whether or not this machine has a GPU.
#   2c. The bundled mitcad-cli as an AI assistant starts it (mitcad#1170):
#      the AppImage's AppRun runs it for `MitCad.AppImage cli ...`
#      (`cli --version` prints the CLI's version, the AppImage's), and with
#      the AppImage running, the chat panel logs the AppImage's mitcad-cli
#      as its bridge, and the command Connect AI Assistant registers (it
#      logs it) is the AppImage file with `cli mcp --connect`; the same
#      command with `mcp --list-instances` lists the running window.
#   2d. Insert › Component from Web's web browser component (mitcad#1654),
#      when there is one (--browser, or the built mitcad's build folder's
#      browser-component): unpacked into a folder of the test's own as a
#      download is unpacked, and loaded by the running AppImage from there
#      (MITCAD_BROWSER_COMPONENT_DIR, so that it looks for no newer one on
#      the internet); its module and libcef come from that folder, GLib from
#      the system's (never usr/lib), and no library is loaded from two
#      places.
#      On a system with a newer GLib than the AppImage was built on (2.86
#      or newer) the module did not load while the AppImage bundled GLib.
#      A package (a zip, tools/browser-package.sh) is first checked to be
#      stripped: `strings` over its module and helper finds none of the
#      build machine's folders (the source tree, the built mitcad's build
#      folder, its CEF distribution; mitcad#1658).
#   2e. The built-in woods and panels show their textures (mitcad#2358):
#      `MitCad.AppImage cli run` of a design with a board in Wood - Birch
#      lists each built-in look with its three images loaded (the SHA-256
#      of core/model-base/textures' files) and gives the wood's base colour
#      as JPEG; the AppImage opens the saved design and its view draws the
#      board with its texture.
#   2f. A tapered Extrude with the bundled mitcad-cli (mitcad#2881): when
#      MITCAD_MITCAD_REPORTED has the reported outlines of GitHub #811
#      (github-811/), `MitCad.AppImage cli run` previews and adds Extrudes
#      of them, 1 degree over 10 mm and over 100 mm, where OCCT's face merge
#      once ended the process: valid solids or the taper's error in words,
#      the cli exiting normally (tools/cli/taper-many-edges-reported-test.py
#      --packaged; skipped without the design).
#   3. The automatic update (docs/updates.md): the AppImage, taking itself
#      for 0.0.0 (MITCAD_TEST_VERSION), finds a release whose manifest signs
#      this AppImage as the linux-x64 download (linux-arm64 on aarch64;
#      mitcad-release, with a key made for the test), served over HTTPS from 127.0.0.1 with a
#      certificate made for the test (tools/update-test-server.py; needs
#      python3 and openssl), with the AppImage's OpenSSL when it has one
#      (the logged TLS library is the bundled libcrypto's version, and the
#      running Mitcad has loaded libssl and libcrypto from its usr/lib
#      only), else one system's pair. With the bundled OpenSSL, first
#      with an OpenSSL configuration (OPENSSL_CONF) that it cannot load,
#      an unknown option: Mitcad falls back to the AppImage's own, logs it
#      once, and the check's TLS works; then with one that loads: no
#      fallback (mitcad#1208). Install downloads and verifies it, Mitcad
#      quits, the download replaces the AppImage (a new file of the same
#      name) and starts as the release, which reports the update.
#      Only a test build reads the tests' variables (the CMake option
#      MITCAD_UPDATE_TEST_HOOKS, mitcad#921; the built mitcad's
#      CMakeCache.txt tells, or without it the AppImage's log). A release's
#      AppImage, without the option, is checked to ignore them instead:
#      its own version, GitHub's addresses, the built-in key only, no
#      request to the test's server.
# Without a working FUSE the AppImage runs with APPIMAGE_EXTRACT_AND_RUN=1.
#
# A trial version's AppImage (mitcad#5973: an identity file beside its
# programs) is recognised by its --version: its desktop file is its own, and
# in the place of the update (3) it is checked to ignore the update tests'
# variables, whatever the build (tools/ui-trial-test.sh tests its updates).
#
# Usage: tools/appimage-test.sh [--skip-stale] [--require-cuda] [--host-floors] [--browser <component>] <AppImage> [<built mitcad>] [<mitcad-release>]
#   --skip-stale (the ctest app.appimage): exit 77, skipped, when there is
#   no AppImage newer than the built mitcad.
#   --require-cuda: the AppImage must have a release's GPU devices (CUDA,
#   HIP and oneAPI); implied when the built mitcad's build folder (its
#   CMakeCache.txt) requires CUDA.
#   --host-floors: the newest glibc, GLIBCXX and CXXABI the AppImage may
#   need are this system's, not the oldest supported system's: for a trial
#   version, which runs on systems as new as the one it was packaged on.
#   --browser: the web browser component's package (its zip) or folder for
#   2d; by default the built mitcad's build folder's browser-component,
#   when it has one (a build with MITCAD_BROWSER_COMPONENT).
# The release tool defaults to build/dev/core/mitcad-release.

SKIP_STALE=0
REQUIRE_CUDA=0
HOST_FLOORS=0
BROWSER=""
while [ $# -gt 0 ]; do
  case $1 in
    --skip-stale) SKIP_STALE=1 ;;
    --require-cuda) REQUIRE_CUDA=1 ;;
    --host-floors) HOST_FLOORS=1 ;;
    --browser)
      BROWSER=${2:?--browser needs a component package or folder}
      shift
      ;;
    *) break ;;
  esac
  shift
done
IMAGE=${1:?usage: tools/appimage-test.sh [--skip-stale] [--require-cuda] [--browser <component>] <AppImage> [<built mitcad>] [<mitcad-release>]}
BUILT=${2:-}
if [ -z "$BROWSER" ] && [ -n "$BUILT" ] && [ -f "$(dirname "$BUILT")/../browser-component/component.json" ]; then
  BROWSER=$(cd "$(dirname "$BUILT")/../browser-component" && pwd)
fi
[ -z "$BROWSER" ] || [ -e "$BROWSER" ] || { echo "FAIL: no web browser component $BROWSER"; exit 1; }
[ -z "$BROWSER" ] || BROWSER=$(readlink -f "$BROWSER")
ROOT=$(cd "$(dirname "$0")/.." && pwd)
RELEASE_TOOL=${3:-$ROOT/build/dev/core/mitcad-release}
# The newest glibc the AppImage may need: Ubuntu 24.04's (and the
# distributions based on it), which docs/user-guide.md promises. A release
# built on a newer system needs that system's glibc (mitcad#789); build it
# on Ubuntu 24.04 (docs/development.md#linux-appimage).
GLIBC_FLOOR=2.39
# Likewise libstdc++, which stays the system's too: the newest symbol
# versions the libstdc++ of Ubuntu 24.04's libstdc++6 package (GCC 14's)
# provides, so a build with g++-14 there is fine.
GLIBCXX_FLOOR=3.4.33
CXXABI_FLOOR=1.3.15
FLOOR_ADVICE="build the release on Ubuntu 24.04"
if [ "$HOST_FLOORS" = 1 ]; then
  # This system's own: its glibc, and the newest symbol versions its
  # libstdc++ defines.
  # newest_defined prefix file: the newest <prefix>_<version> in the file.
  newest_defined() { grep -aoE "\b${1}_[0-9]+(\.[0-9]+)*" "$2" | sed "s/^${1}_//" | sort -V | tail -1; }
  host_stdcxx=$(ldconfig -p | awk -v arch="$(uname -m)" \
    '$1 == "libstdc++.so.6" && (arch != "x86_64" || /x86-64/) { print $NF; exit }')
  [ -f "$host_stdcxx" ] || { echo "FAIL: --host-floors: this system's libstdc++.so.6 was not found"; exit 1; }
  GLIBC_FLOOR=$(getconf GNU_LIBC_VERSION | awk '{ print $2 }')
  GLIBCXX_FLOOR=$(newest_defined GLIBCXX "$host_stdcxx")
  CXXABI_FLOOR=$(newest_defined CXXABI "$host_stdcxx")
  [ -n "$GLIBC_FLOOR" ] && [ -n "$GLIBCXX_FLOOR" ] && [ -n "$CXXABI_FLOOR" ] ||
    { echo "FAIL: --host-floors: this system's glibc and libstdc++ versions could not be read"; exit 1; }
  FLOOR_ADVICE="it was not made on this system"
  echo "Floors of this system: glibc $GLIBC_FLOOR, GLIBCXX_$GLIBCXX_FLOOR, CXXABI_$CXXABI_FLOOR"
fi
# The AppImage is tested on the architecture it was built for: its release
# asset's name (cmake/AppImage.cmake) and the platform the automatic
# updates name it by (app/update/UpdateSettings.cpp).
case "$(uname -m)" in
  aarch64) ASSET_ARCH=aarch64 PLATFORM=linux-arm64 ;;
  *) ASSET_ARCH=x86_64 PLATFORM=linux-x64 ;;
esac
# The build folder of the built mitcad (<build>/app/mitcad): a release
# configure asks for CUDA there (cmake/Render.cmake).
if [ -n "$BUILT" ] && grep -qE '^MITCAD_RENDER_REQUIRED_DEVICES:[A-Z]+=.*\bCUDA\b' \
  "$(dirname "$BUILT")/../CMakeCache.txt" 2> /dev/null; then
  REQUIRE_CUDA=1
fi
if [ "$SKIP_STALE" = 1 ] && { [ ! -f "$IMAGE" ] || { [ -n "$BUILT" ] && [ "$IMAGE" -ot "$BUILT" ]; }; }; then
  echo "SKIP: no AppImage of this build; run: cmake --build --preset dev --target appimage"
  exit 77
fi
[ -f "$IMAGE" ] || { echo "FAIL: no AppImage $IMAGE"; exit 1; }
IMAGE=$(readlink -f "$IMAGE")

source "$ROOT/tools/ui-test-lib.sh"
# Whether the AppImage reads the update tests' variables (mitcad#921): ON,
# OFF, or empty (no build folder: section 3 asks the AppImage).
HOOKS=""
[ -n "$BUILT" ] && HOOKS=$(ui_update_test_hooks "$BUILT")

WORK=$(mktemp -d /tmp/mitcad-appimage.XXXXXX)
# The AppImage runtime extracts into $TMPDIR with APPIMAGE_EXTRACT_AND_RUN
# and removes the folder only when the app exits normally: a killed or
# timed-out run left /tmp/appimage_extracted_* (about 600 MB of tmpfs each,
# charged to the job's memory, mitcad#1340). Inside $WORK the cleanup trap
# removes it whatever way the run ends.
mkdir -p "$WORK/tmp"
export TMPDIR=$WORK/tmp
APPS=$WORK/apps
COPY=$APPS/Mitcad.AppImage
WWW=$WORK/www
SERVER=""
cleanup() {
  ui_cleanup
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  rm -rf "$WORK"
}
trap cleanup EXIT
# A run stopped by a signal (a timeout, Ctrl+C) still cleans up.
trap 'exit 143' TERM HUP
trap 'exit 130' INT

for tool in python3 openssl readelf objdump ldd; do
  command -v "$tool" > /dev/null || ui_fail "$tool is required"
done
[ -x "$RELEASE_TOOL" ] || ui_fail "no release tool at $RELEASE_TOOL"
echo "AppImage: $IMAGE ($(du -h "$IMAGE" | cut -f1))"

# library_ok path dir: a library inside dir (the AppImage's) or in one of the
# system's library folders.
library_ok() {
  case $1 in
    "$2"/*) return 0 ;;
    /lib/* | /lib64/* | /usr/lib/* | /usr/lib64/* | /lib32/* | /usr/lib32/*) return 0 ;;
  esac
  return 1
}

# woods_script folder: a mitcad-cli script (tools/cli/tests' form) that
# gives a board the built-in Wood - Birch (F1.b0) and expects the
# appearances query to list each built-in look of the folder's images
# (<id>-color.jpg, -normal.jpg, -roughness.jpg) with its three images
# loaded, embedded with those files' SHA-256, and appearance_image to give
# the wood's base colour as JPEG (mitcad#2358). Without the images the
# looks have no texture, and the expectations fail.
woods_script() {
  python3 - "$1" << 'EOF'
import hashlib
import json
import pathlib
import sys

folder = pathlib.Path(sys.argv[1])
ids = sorted(p.name[: -len("-color.jpg")] for p in folder.glob("*-color.jpg"))
if "wood_birch" not in ids:
    sys.exit(f"no built-in looks' images (wood_birch-color.jpg) in {folder}")


def image(name):
    digest = hashlib.sha256((folder / name).read_bytes()).hexdigest()
    return {"path": name, "embedded": True, "image_sha256": digest}


steps = [
    {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 600,
                                   "width": 200, "height": 18, "operation": "new_body"}},
    {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "wood_birch"},
    {"expect": {"query": {"query": "bodies"}, "result": [{"uid": "F1.b0", "appearance": "wood_birch"}]}},
]
for look in ids:
    texture = image(f"{look}-color.jpg")
    texture["normal"] = image(f"{look}-normal.jpg")
    texture["roughness"] = image(f"{look}-roughness.jpg")
    steps.append({"expect": {"query": {"query": "appearances"},
                             "some": {"id": look, "library": True, "texture": texture}}})
color = image("wood_birch-color.jpg")["image_sha256"]
steps.append({"expect": {"query": {"query": "appearance_image", "id": "wood_birch"},
                         "result": {"format": "jpeg", "sha256": color}}})
json.dump(steps, sys.stdout, indent=1)
print()
EOF
}

echo "--- 1. What the AppImage holds"
(cd "$WORK" && "$IMAGE" --appimage-extract > /dev/null) || ui_fail "--appimage-extract failed"
DIR=$WORK/squashfs-root
for file in AppRun mitcad.desktop mitcad.png .DirIcon usr/bin/mitcad usr/bin/mitcad-cli usr/bin/qt.conf \
  usr/share/applications/mitcad.desktop usr/share/icons/hicolor/256x256/apps/mitcad.png \
  usr/plugins/platforms/libqxcb.so usr/plugins/xcbglintegrations/libqxcb-glx-integration.so \
  usr/plugins/xcbglintegrations/libqxcb-egl-integration.so usr/plugins/platforms/libqwayland.so \
  usr/plugins/wayland-shell-integration/libxdg-shell.so \
  usr/plugins/wayland-graphics-integration-client/libqt-plugin-wayland-egl.so \
  usr/plugins/imageformats/libqsvg.so usr/plugins/iconengines/libqsvgicon.so \
  usr/plugins/tls/libqopensslbackend.so usr/plugins/printsupport/libcupsprintersupport.so \
  usr/share/doc/mitcad/LICENSE usr/share/doc/mitcad/THIRD-PARTY-NOTICES.txt \
  usr/share/doc/mitcad/licenses/droid-sans/LICENSE.txt \
  usr/share/doc/mitcad/licenses/relief-singleline/OFL.txt usr/share/doc/mitcad/licenses/qtkeychain/COPYING; do
  [ -e "$DIR/$file" ] || ui_fail "the AppImage has no $file"
done
# The chat's WebP and PDF references (mitcad#5480, mitcad#5589): Qt's image
# plugins of the qtimageformats and qtpdf modules and Qt PDF itself, which
# --chat-references below needs to say both readable.
for file in usr/plugins/imageformats/libqwebp.so usr/plugins/imageformats/libqpdf.so \
  usr/plugins/imageformats/libqtiff.so usr/plugins/imageformats/libqtga.so \
  usr/plugins/imageformats/libqwbmp.so usr/plugins/imageformats/libqicns.so usr/lib/libQt6Pdf.so.6; do
  [ -e "$DIR/$file" ] || ui_fail "the AppImage has no $file"
done
# The annotations' lettering (mitcad#902) and its licence, when the source
# has it (third_party/fonts/iso-lettering).
if [ -e "$(dirname "$0")/../third_party/fonts/iso-lettering/lettering.ttf" ]; then
  for file in usr/share/mitcad/fonts/lettering.ttf usr/share/doc/mitcad/licenses/iso-lettering/LICENSE.txt; do
    [ -e "$DIR/$file" ] || ui_fail "the AppImage has no $file"
  done
fi
# Check the shipped MitCad and Qt dialog catalogues.
while read -r code _; do
  case $code in '' | '#'*) continue ;; esac
  [ -s "$DIR/usr/share/mitcad/translations/mitcad_$code.qm" ] ||
    ui_fail "the AppImage has no usr/share/mitcad/translations/mitcad_$code.qm"
done < "$ROOT/app/translations/languages.txt"
for code in fi it ja zh_CN uk pt_BR es de fr pl hu cs ko pt_PT bg ro hr el nl ga lv mt lt sv sk sl da et tr vi; do
  [ -s "$DIR/usr/share/mitcad/translations/qtbase_$code.qm" ] ||
    ui_fail "the AppImage has no usr/share/mitcad/translations/qtbase_$code.qm"
done
[ ! -e "$DIR/usr/share/mitcad/translations/mitcad_xx.qm" ] || ui_fail "the AppImage has the tests' pseudo-language"
echo "ok   the interface languages' catalogues, without the pseudo-language"
# The built-in woods' and panels' textures (mitcad#2186), once, as files
# in usr/share/mitcad/textures, which mitcad and mitcad-cli read at run
# time (mitcad#2218): each image of core/model-base/textures, unchanged.
textures=0
for image in "$ROOT"/core/model-base/textures/*.jpg; do
  name=$(basename "$image")
  cmp -s "$image" "$DIR/usr/share/mitcad/textures/$name" ||
    ui_fail "the AppImage has no usr/share/mitcad/textures/$name of core/model-base/textures"
  textures=$((textures + 1))
done
[ "$textures" -gt 0 ] || ui_fail "no texture images in core/model-base/textures"
echo "ok   the $textures built-in texture images in usr/share/mitcad/textures"
# ... and only there (mitcad#2251): no program in usr/bin carries a copy of
# them built in, as mitcad and mitcad-cli each did with include_bytes!
# before mitcad#2218 (the AppImage then had the images twice, about 4.6 MB
# each). A run of 64 bytes from the middle of each image is looked
# for in each file of usr/bin.
copies=$(python3 - "$ROOT/core/model-base/textures" "$DIR/usr/bin" << 'EOF'
import pathlib
import sys

needles = []
for image in sorted(pathlib.Path(sys.argv[1]).glob("*.jpg")):
    data = image.read_bytes()
    needles.append((image.name, data[len(data) // 2:len(data) // 2 + 64]))
for program in sorted(pathlib.Path(sys.argv[2]).iterdir()):
    if program.is_file() and not program.is_symlink():
        data = program.read_bytes()
        for name, needle in needles:
            if needle in data:
                print(f"{program.name}: {name}")
EOF
) || ui_fail "could not look for texture images in the AppImage's programs"
[ -z "$copies" ] ||
  ui_fail "programs in usr/bin carry the texture images built in: $(echo "$copies" | head -3 | tr '\n' ' ')"
echo "ok   no program in usr/bin carries a copy of the texture images"
# Qt's D-Bus module: the keychain's (KWallet, the Secret Service); Print
# Support: File › Print (mitcad#1089).
for library in libQt6Core libQt6Widgets libQt6Network libQt6Svg libQt6PrintSupport libQt6XcbQpa libQt6DBus libTKernel libTKV3d libTKOpenGl; do
  compgen -G "$DIR/usr/lib/$library.so*" > /dev/null || ui_fail "the AppImage has no $library"
done
# Each bundled OCCT library calls its own copies of its functions, never
# the throwing copies mitcad and mitcad-cli export (mitcad#2881).
bash "$ROOT/tools/occt-own-functions-test.sh" "$DIR/usr/lib" ||
  ui_fail "the AppImage's OCCT libraries can call the executables' copies of their functions"
# Exec=mitcad with the file or the MitCad link after "--" (%u: a file since
# mitcad#2527, a mitcad:// link since mitcad#2403).
grep -qx 'Exec=mitcad -- %u' "$DIR/mitcad.desktop" || ui_fail "the desktop file does not start mitcad"
# MitCad links (mitcad#2403): the desktop file takes mitcad:// links.
grep -qE '^MimeType=(.*;)?x-scheme-handler/mitcad;' "$DIR/mitcad.desktop" ||
  ui_fail "the desktop file takes no mitcad:// links"
# The entry point (packaging/linux/AppRun, mitcad#1170): `cli` runs
# mitcad-cli, anything else mitcad; behind linuxdeploy's hooks script, if
# it made one.
entry=$DIR/AppRun
[ -e "$DIR/AppRun.wrapped" ] && entry=$DIR/AppRun.wrapped
[ -f "$entry" ] && [ ! -L "$entry" ] && grep -qF 'usr/bin/mitcad-cli' "$entry" && grep -qF 'usr/bin/mitcad"' "$entry" ||
  ui_fail "the AppImage's $(basename "$entry") is not packaging/linux/AppRun"
echo "ok   the entry point runs mitcad-cli for 'cli', else mitcad"
# The HEIF decoder of image references (mitcad#850) when mitcad links it
# (MITCAD_HEIF): shared libraries of their own, and their licence texts.
# readelf's output is read whole before it is searched (mitcad#7769).
dynamic=$(readelf -d "$DIR/usr/bin/mitcad") || ui_fail "readelf could not read usr/bin/mitcad"
if grep -q 'NEEDED.*libheif' <<< "$dynamic"; then
  for library in libheif libde265; do
    compgen -G "$DIR/usr/lib/$library.so*" > /dev/null || ui_fail "the AppImage has no $library"
    [ -e "$DIR/usr/share/doc/mitcad/licenses/vcpkg/$library/copyright" ] ||
      ui_fail "the AppImage has no licence text of $library"
  done
  grep -q "libheif" "$DIR/usr/share/doc/mitcad/THIRD-PARTY-NOTICES.txt" || ui_fail "the notices do not list libheif"
  echo "ok   libheif and libde265 as shared libraries, with their licence texts"
else
  # Without it (releases): the distribution's libheif, loaded at run time
  # by name (mitcad#1304), neither linked nor shipped.
  for library in libheif libde265; do
    if compgen -G "$DIR/usr/lib/$library.so*" > /dev/null; then
      ui_fail "the AppImage ships $library, which only a build with MITCAD_HEIF may"
    fi
  done
  echo "ok   no libheif or libde265 shipped: the distribution's libheif decodes HEIF"
fi
echo "ok   the executables, the desktop file, the icon, Qt's plugins, OCCT and the licences"
[ -e "$DIR/usr/bin/mitcad-render" ] || ui_fail "the AppImage has no render worker usr/bin/mitcad-render"
for file in usr/share/doc/mitcad/licenses/cycles/LICENSE usr/share/doc/mitcad/licenses/cycles/BSD-3-Clause-license.txt \
  usr/share/doc/mitcad/licenses/openimagedenoise/LICENSE.txt usr/share/doc/mitcad/licenses/vcpkg/embree/copyright; do
  [ -e "$DIR/$file" ] || ui_fail "the AppImage has no $file"
done
for library in libembree4 libtbb libOpenImageIO libOpenColorIO libOpenImageDenoise libOpenImageDenoise_core \
  libOpenImageDenoise_device_cpu; do
  compgen -G "$DIR/usr/lib/$library.so*" > /dev/null || ui_fail "the AppImage has no $library"
done
for name in Cycles "Open Image Denoise" Embree OpenImageIO OpenColorIO; do
  grep -q "$name" "$DIR/usr/share/doc/mitcad/THIRD-PARTY-NOTICES.txt" || ui_fail "the notices do not list $name"
done
# Only the worker loads the renderer's libraries.
render_libraries='libembree|libtbb|libOpenImageIO|libOpenColorIO|libOpenImageDenoise|libOpenEXR|libcrypto'
if env -i /usr/bin/ldd "$DIR/usr/bin/mitcad" | grep -E "$render_libraries"; then
  ui_fail "mitcad links the renderer's libraries"
fi
echo "ok   the render worker mitcad-render, its libraries and their licences; mitcad links none of them"
# OpenSSL (mitcad#954, packaging/linux/make-appimage.sh): libssl.so.3 and
# libcrypto.so.3 both bundled, which Qt's TLS plugin then loads from
# usr/lib, or both the system's; never one of each, which mixes two
# OpenSSL builds in one process. The bundled libcrypto's run-time folders
# (OPENSSLDIR, ENGINESDIR, MODULESDIR) are none of the build machine's.
openssl_dir() { grep -aoE "$1: \"[^\"]*\"" "$2" | head -1 | sed -E "s/^$1: \"(.*)\"\$/\1/"; }
BUNDLED_TLS=""
ssl_bundled=$(compgen -G "$DIR/usr/lib/libssl.so*")
crypto_bundled=$(compgen -G "$DIR/usr/lib/libcrypto.so*")
if [ -n "$ssl_bundled" ] && [ -n "$crypto_bundled" ]; then
  [ -f "$DIR/usr/lib/libssl.so.3" ] && [ -f "$DIR/usr/lib/libcrypto.so.3" ] ||
    ui_fail "the AppImage's OpenSSL is not libssl.so.3 and libcrypto.so.3: $(basename -a $ssl_bundled $crypto_bundled | tr '\n' ' ')"
  BUNDLED_TLS=$(grep -aoE 'OpenSSL [0-9]+\.[0-9]+\.[0-9]+[^ [:cntrl:]]* +[0-9]+ [A-Z][a-z]+ [0-9]{4}' \
    "$DIR/usr/lib/libcrypto.so.3" | head -1)
  [ -n "$BUNDLED_TLS" ] || ui_fail "no version text in the bundled libcrypto.so.3"
  folders=""
  for name in OPENSSLDIR ENGINESDIR MODULESDIR; do
    folder=$(openssl_dir "$name" "$DIR/usr/lib/libcrypto.so.3")
    case $folder in
      "${HOME:-/no-home-set}"/* | "$ROOT"/* | */vcpkg_installed/* | */vcpkg/*)
        ui_fail "the bundled libcrypto's $name is the build machine's $folder" ;;
    esac
    folders="$folders, $name ${folder:-none}"
  done
  # The configuration MitCad loads where the system's does not (mitcad#1208).
  cmp -s "$DIR/usr/share/mitcad/openssl.cnf" "$ROOT/packaging/linux/openssl.cnf" ||
    ui_fail "the AppImage has no usr/share/mitcad/openssl.cnf of packaging/linux"
  echo "ok   libssl.so.3 and libcrypto.so.3 bundled ($BUNDLED_TLS$folders), and the AppImage's own openssl.cnf"
elif [ -n "$ssl_bundled$crypto_bundled" ]; then
  ui_fail "the AppImage bundles $(basename -a $ssl_bundled $crypto_bundled | tr '\n' ' ')without its pair, so Qt's TLS would mix it with the system's"
else
  echo "ok   no bundled OpenSSL: Qt's TLS loads the system's libssl and libcrypto"
fi
# No file names a folder of the build machine that libraries are looked up
# in (mitcad#954: the bundled libcrypto's ENGINESDIR and MODULESDIR were
# vcpkg's install folder): vcpkg's install trees, the render libraries'
# prefix and the built executables' RUNPATHs. Source file names in
# messages (OCCT's, Cycles', the Rust crates') are no such folders.
lookup=(-e /vcpkg_installed/)
if [ -n "$BUILT" ]; then
  for program in "$BUILT" "$(dirname "$BUILT")/mitcad-render"; do
    [ -f "$program" ] || continue
    while IFS= read -r path; do
      case $path in
        '' | '$ORIGIN'*) ;;
        *) lookup+=(-e "$path") ;;
      esac
    done < <(readelf -d "$program" | sed -n 's/.*(R*U*N*PATH).*\[\(.*\)\]$/\1/p' | tr ':' '\n')
  done
  deps=$(sed -n 's/^MITCAD_RENDER_DEPS:[A-Z]*=//p' "$(dirname "$BUILT")/../CMakeCache.txt" 2> /dev/null)
  [ -n "$deps" ] && lookup+=(-e "$deps/install/" -e "$deps/vcpkg_installed")
fi
carriers=$(grep -rlaF "${lookup[@]}" "$DIR" | sed "s|^$DIR/||")
[ -z "$carriers" ] || ui_fail "these files name the build machine's library folders ($(printf '%s ' "${lookup[@]}" | sed 's/-e //g')): $(echo $carriers)"
echo "ok   no file names the build machine's library folders"
# GLib (mitcad#1654, packaging/linux/make-appimage.sh): the system's, which
# the web browser component's libraries load too; and libcups, the system's
# print service's own (mitcad#1089); Wayland's client libraries, which the
# system's EGL loads too (mitcad#2031).
for library in libglib-2.0 libgobject-2.0 libgio-2.0 libgmodule-2.0 libgthread-2.0 libcups \
  libwayland-client libwayland-cursor libwayland-egl; do
  if compgen -G "$DIR/usr/lib/$library.so*" > /dev/null; then
    ui_fail "the AppImage bundles $library, which stays the system's"
  fi
done
echo "ok   GLib, libcups and Wayland's libraries are the system's, none in usr/lib"
# The CUDA kernels (mitcad#202): a release must have them, with cuew's
# licence, whatever this machine's GPU.
CUBINS=$(compgen -G "$DIR/usr/lib/mitcad/cycles/lib/kernel_sm_*.cubin.zst" | wc -l)
if [ "$CUBINS" -gt 0 ]; then
  [ -e "$DIR/usr/share/doc/mitcad/licenses/cycles/cuew-license.txt" ] || ui_fail "the AppImage has CUDA kernels but no cuew licence"
  echo "ok   $CUBINS CUDA kernels ($(du -ch "$DIR"/usr/lib/mitcad/cycles/lib/* | tail -1 | cut -f1)) and cuew's licence"
elif [ "$REQUIRE_CUDA" = 1 ]; then
  ui_fail "a release AppImage without CUDA kernels (usr/lib/mitcad/cycles/lib/kernel_sm_*.cubin.zst)"
else
  echo "note no CUDA kernels (a renderer without its CUDA device)"
fi
# The HIP kernels with hipew's licence, and the oneAPI device's libraries
# (its kernels, the SYCL runtime and the Level Zero adapters it opens by
# name) with theirs (mitcad#7165).
FATBINS=$(compgen -G "$DIR/usr/lib/mitcad/cycles/lib/kernel_gfx*.fatbin.zst" | wc -l)
if [ "$FATBINS" -gt 0 ]; then
  [ -e "$DIR/usr/share/doc/mitcad/licenses/cycles/hipew-license.txt" ] || ui_fail "the AppImage has HIP kernels but no hipew licence"
  echo "ok   $FATBINS HIP kernels ($(du -ch "$DIR"/usr/lib/mitcad/cycles/lib/kernel_gfx* | tail -1 | cut -f1)) and hipew's licence"
elif [ "$REQUIRE_CUDA" = 1 ]; then
  ui_fail "a release AppImage without HIP kernels (usr/lib/mitcad/cycles/lib/kernel_gfx*.fatbin.zst)"
else
  echo "note no HIP kernels (a renderer without its HIP device)"
fi
if [ -e "$DIR/usr/lib/libcycles_kernel_oneapi_jit.so" ]; then
  for library in libsycl libur_loader libur_adapter_level_zero libur_adapter_level_zero_v2 libumf; do
    compgen -G "$DIR/usr/lib/$library.so.*" > /dev/null || ui_fail "the AppImage has oneAPI kernels but no $library"
  done
  for name in sycl unified-runtime unified-memory-framework unified-memory-framework-hwloc level-zero; do
    [ -e "$DIR/usr/share/doc/mitcad/licenses/cycles/$name-license.txt" ] ||
      ui_fail "the AppImage has the SYCL runtime but no $name-license.txt"
  done
  compgen -G "$DIR/usr/lib/libze_loader.so*" > /dev/null && ui_fail "the AppImage bundles libze_loader, which comes with the GPU's driver"
  echo "ok   the oneAPI kernels ($(du -h "$DIR/usr/lib/libcycles_kernel_oneapi_jit.so" | cut -f1)), the SYCL runtime and their licences"
elif [ "$REQUIRE_CUDA" = 1 ]; then
  ui_fail "a release AppImage without oneAPI kernels (usr/lib/libcycles_kernel_oneapi_jit.so)"
else
  echo "note no oneAPI kernels (a renderer without its oneAPI device)"
fi

elves=0
glibc=2.0
qt_users=0
REAL_DIR=$(readlink -f "$DIR")
# newer a b: whether version a is newer than version b.
newer() {
  [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]
}
# check_versions name file: fails when the file needs a GLIBC_, GLIBCXX_
# or CXXABI_ symbol version newer than its floor; a static file needs none.
check_versions() {
  local symbols prefix floor newest
  symbols=$(objdump -T "$2" 2> /dev/null)
  for prefix in GLIBC GLIBCXX CXXABI; do
    floor=${prefix}_FLOOR
    floor=${!floor}
    newest=$(grep -oE "\b${prefix}_[0-9]+(\.[0-9]+)*" <<< "$symbols" | sed "s/^${prefix}_//" | sort -V | tail -1)
    [ -n "$newest" ] || continue
    newer "$newest" "$floor" &&
      ui_fail "$1 needs ${prefix}_$newest, newer than ${prefix}_FLOOR $floor; $FLOOR_ADVICE"
    [ "$prefix" = GLIBC ] && newer "$newest" "$glibc" && glibc=$newest
  done
  return 0
}
# The AppImage's runtime: a static one needs no glibc.
check_versions "the AppImage's runtime" "$IMAGE"
while IFS= read -r -d '' file; do
  [ "$(head -c 4 "$file" | od -An -c | tr -d ' ')" = '177ELF' ] || continue
  elves=$((elves + 1))
  relative=${file#"$DIR"/}
  sections=$(readelf -SW "$file") || ui_fail "$relative: readelf could not read its sections"
  [[ $sections != *" .debug_info "* ]] ||
    ui_fail "$relative has debug information (.debug_info), which packaging/linux/strip-elf-files.sh strips"
  dynamic=$(readelf -d "$file" 2> /dev/null)
  runpath=$(sed -n 's/.*(R*U*N*PATH).*\[\(.*\)\]$/\1/p' <<< "$dynamic")
  runpaths=$(tr ':' '\n' <<< "$runpath")
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    case $path in
      '$ORIGIN' | '$ORIGIN/'*) ;;
      *) ui_fail "$relative: RUNPATH $path is not inside the AppImage" ;;
    esac
  done <<< "$runpaths"
  # Qt only from the AppImage (mitcad#789): each libQt6 library the file
  # links is found through its own RUNPATH, inside the AppImage, so the
  # loader never takes a system's Qt instead (whatever was loaded before).
  while IFS= read -r library; do
    [ -n "$library" ] || continue
    found=""
    while IFS= read -r path; do
      [ -n "$path" ] || continue
      below=${path#\$ORIGIN} # every entry starts with $ORIGIN (above)
      candidate=$(readlink -f "$(dirname "$file")$below/$library")
      case $candidate in
        "$REAL_DIR"/*) [ -f "$candidate" ] && found=$candidate ;;
      esac
    done <<< "$runpaths"
    [ -n "$found" ] || ui_fail "$relative: its RUNPATH ($runpath) does not find $library in the AppImage, so a system's Qt would be loaded"
    qt_users=$((qt_users + 1))
  done < <(sed -n 's/.*(NEEDED).*\[\(libQt6[^]]*\)\]$/\1/p' <<< "$dynamic")
  check_versions "$relative" "$file"
  # The runtime loader's view of it, without the caller's environment
  # (no LD_LIBRARY_PATH). A file that links nothing (a static one) has none;
  # ldd failing on any other is a fault, not a file to skip.
  grep -q '(NEEDED)' <<< "$dynamic" || continue
  needs=$(env -i /usr/bin/ldd "$file" 2>&1) || ui_fail "$relative: ldd failed: $(head -3 <<< "$needs")"
  while read -r name arrow path _; do
    [ "$arrow" = "=>" ] || continue
    [ "$path" = not ] && ui_fail "$relative: $name not found"
    library_ok "$path" "$DIR" || ui_fail "$relative: $name from $path, outside the AppImage and the system"
    case $name:$path in
      libQt6*:"$DIR"/*) ;;
      libQt6*) ui_fail "$relative: $name from $path, not the AppImage's Qt" ;;
    esac
  done <<< "$needs"
done < <(find "$DIR" -type f -print0)
[ "$elves" -gt 50 ] || ui_fail "only $elves ELF files"
[ "$qt_users" -gt 0 ] || ui_fail "no ELF file links Qt"
echo "ok   $elves ELF files: libraries inside the AppImage or the system's, RUNPATHs inside it, Qt only the AppImage's"
echo "ok   no ELF file has debug information"
echo "ok   the AppImage needs glibc $glibc or newer (at most $GLIBC_FLOOR), libstdc++ at most GLIBCXX_$GLIBCXX_FLOOR and CXXABI_$CXXABI_FLOOR"
# Where the programs find the texture images (mitcad#2358): the model
# looks beside the running program first (usr/bin/../share/mitcad/textures
# here), then in the source tree's core/model-base/textures, which a
# user's system does not have but the machine that built the AppImage
# does, so the textures of section 2e would show from there too. Here the
# extracted copy's first base colour image is made the second's: its
# mitcad-cli, with an empty environment, must list that changed image, as
# read from usr/share/mitcad/textures, and no other copy.
installed=$DIR/usr/share/mitcad/textures
colors=("$installed"/*-color.jpg)
[ "${#colors[@]}" -ge 2 ] && ! cmp -s "${colors[0]}" "${colors[1]}" ||
  ui_fail "usr/share/mitcad/textures has not two different base colour images"
chmod u+w "${colors[0]}" && cp "${colors[1]}" "${colors[0]}" ||
  ui_fail "could not change ${colors[0]##*/} in the extracted AppImage"
woods_script "$installed" > "$WORK/woods-extracted.json" || ui_fail "could not write the built-in looks' script"
mkdir -p "$WORK/home"
woods=$(cd "$WORK" && env -i HOME="$WORK/home" PATH=/usr/bin:/bin TMPDIR="$TMPDIR" \
  "$DIR/usr/bin/mitcad-cli" run "$WORK/woods-extracted.json" 2>&1) ||
  ui_fail "the extracted mitcad-cli did not read the textures of usr/share/mitcad/textures (${colors[0]##*/} there changed to ${colors[1]##*/}): $(tail -5 <<< "$woods")"
echo "ok   the extracted mitcad-cli reads the ${#colors[@]} built-in looks' textures from usr/share/mitcad/textures, no other copy"
rm -rf "$DIR"

echo "--- 2. Started with an empty environment"
ui_start_display
mkdir -p "$APPS" "$WORK/home"
cp "$IMAGE" "$COPY"
chmod 755 "$COPY"
plain() {
  env -i DISPLAY="$DISPLAY" HOME="$WORK/home" PATH=/usr/bin:/bin MITCAD_NO_UPDATE_CHECK=1 \
    TMPDIR="$TMPDIR" ${APPIMAGE_EXTRACT_AND_RUN:+APPIMAGE_EXTRACT_AND_RUN=1} "$@"
}
if ! output=$(cd "$WORK" && plain "$COPY" --version 2>&1); then
  echo "note FUSE does not work here ($(echo "$output" | head -1)); APPIMAGE_EXTRACT_AND_RUN=1"
  export APPIMAGE_EXTRACT_AND_RUN=1
  output=$(cd "$WORK" && plain "$COPY" --version 2>&1) || ui_fail "--version failed: $output"
fi
VERSION=$(echo "$output" | sed -n 's/^MitCad //p')
[ -n "$VERSION" ] || ui_fail "no version: $output"
# A trial's channel (mitcad#5973); empty: a release.
TRIAL=$(echo "$output" | sed -n 's/^trial: channel \([^,]*\),.*/\1/p')
grep -q "^trial identity: not valid" <<< "$output" && ui_fail "the AppImage's identity file is not valid: $output"
if [ -n "$TRIAL" ]; then
  grep -qx "update test hooks: ignored" <<< "$output" || ui_fail "the trial does not say that it ignores the update tests' variables: $output"
  echo "ok   a trial version of the channel $TRIAL"
elif [ -n "$BUILT" ]; then
  [ "$("$BUILT" --version | sed -n 's/^MitCad //p')" = "$VERSION" ] || ui_fail "the AppImage is not the build's version"
fi
echo "ok   --version: MitCad $VERSION"
# The chat's WebP and PDF references (mitcad#5480): every package reads
# both (Qt's WebP plugin and Qt PDF deployed in it), whatever the build was
# configured with.
references=$(cd "$WORK" && plain "$COPY" --chat-references 2>&1) || ui_fail "--chat-references failed: $references"
grep -q "^Chat references: WebP readable, PDF readable;" <<< "$references" ||
  ui_fail "the AppImage does not read both WebP and PDF files: $references"
echo "ok   $references"

(cd "$WORK" && plain "$COPY" --demo --screenshot "$WORK/demo.png" > "$WORK/plain.log" 2>&1) &
starter=$!
window=""
for _ in $(seq 1 150); do
  window=$(xdotool search --onlyvisible --name "$UI_TITLE_PATTERN" 2> /dev/null | head -1)
  [ -n "$window" ] && break
  sleep 0.1
done
[ -n "$window" ] || { cat "$WORK/plain.log"; ui_fail "the AppImage showed no window"; }
pid=$(xdotool getwindowpid "$window")
appdir=$(tr '\0' '\n' < "/proc/$pid/environ" | sed -n 's/^APPDIR=//p')
[ -n "$appdir" ] || ui_fail "Mitcad runs without the AppImage's APPDIR"
loaded=$(grep -oE '/[^ ]+\.so[.0-9]*$' "/proc/$pid/maps" | sort -u)
count=0
while IFS= read -r library; do
  library_ok "$library" "$appdir" || ui_fail "Mitcad loaded $library"
  count=$((count + 1))
done <<< "$loaded"
grep -q "^$appdir/usr/lib/libTKernel" <<< "$loaded" || ui_fail "OCCT is not the AppImage's"
grep -q "^$appdir/usr/plugins/platforms/libqxcb.so" <<< "$loaded" || ui_fail "Qt's X11 plugin is not the AppImage's"
echo "ok   $count libraries loaded, from $appdir and the system's folders"
wait "$starter" || { cat "$WORK/plain.log"; ui_fail "the screenshot run failed"; }
read -r width height <<< "$(ui_png_size "$WORK/demo.png")"
[ "${width:-0}" -gt 0 ] && [ "${height:-0}" -gt 0 ] || ui_fail "no screenshot"
echo "ok   the demo block's screenshot ($(stat -c %s "$WORK/demo.png") bytes)"
entry=$WORK/home/.local/share/applications/mitcad.desktop
entry_name=MitCad
if [ -n "$TRIAL" ]; then
  [ -e "$entry" ] && ui_fail "the trial wrote the release's desktop file $entry"
  entry=$WORK/home/.local/share/applications/mitcad-trial-$TRIAL.desktop
  entry_name="MitCad Trial — $TRIAL"
  grep -qE "^MimeType=|x-scheme-handler" "$entry" && ui_fail "the trial's desktop file takes files or links: $entry"
  for file in mime/packages/mitcad.xml thumbnailers/mitcad.thumbnailer; do
    [ -e "$WORK/home/.local/share/$file" ] && ui_fail "the trial wrote $file in the user's data folder"
  done
fi
# Exec="<the AppImage>", with the arguments the packaged entry carries
# (Exec=mitcad -- %u becomes Exec="<the AppImage>" -- %u).
grep -qxF "Exec=\"$COPY\" -- %u" "$entry" || ui_fail "no desktop file running the AppImage in $entry"
# The keys AppImage managers list programs by (mitcad#2413).
grep -qxF "TryExec=$COPY" "$entry" || ui_fail "no TryExec naming the AppImage in $entry"
grep -qxF "X-AppImage-Name=$entry_name" "$entry" || ui_fail "no X-AppImage-Name in $entry"
grep -qxF "X-AppImage-Version=$VERSION" "$entry" || ui_fail "no X-AppImage-Version=$VERSION in $entry"
[ -f "$WORK/home/.local/share/icons/hicolor/256x256/apps/mitcad.png" ] || ui_fail "no icon in the user's data folder"
echo "ok   the desktop file and the icons in the user's data folder"
# The saved interface language (mitcad#7064): in a start as it is, and in one
# that the graphics check begins again in the same process, which found no
# catalogue folder and opened in English.
stored=Mitcad
[ -z "$TRIAL" ] || stored="MitCad Trial $TRIAL"
for failure in none start; do
  mkdir -p "$WORK/language-$failure/$stored"
  printf '[interface]\nlanguage=es\n' > "$WORK/language-$failure/$stored/$stored.conf"
  log=$WORK/language-$failure.log
  (cd "$WORK" && plain XDG_CONFIG_HOME="$WORK/language-$failure" MITCAD_TEST_GL_FAILURE=$failure \
    timeout 120 "$COPY" --demo --screenshot "$WORK/language.png" > "$log" 2>&1) ||
    { cat "$log"; ui_fail "the run with a saved language failed (MITCAD_TEST_GL_FAILURE=$failure)"; }
  restarts=$(grep -c '^Graphics check: starting again on ' "$log")
  if [ "$failure" = start ]; then
    [ "$restarts" -gt 0 ] || ui_fail "MITCAD_TEST_GL_FAILURE=start did not start MitCad again"
  fi
  grep -qxF 'Language: es (preference)' "$log" ||
    ui_fail "the saved language es is not used (starts again: $restarts): $(grep '^Language: ' "$log")"
  echo "ok   the saved interface language, with $restarts start(s) again after the graphics check"
done

echo "--- 2b. View > Rendered with the AppImage's render worker"
export MITCAD_RENDER_SAMPLES=4
UI_GDB=0 UI_APP=$COPY ui_start_app --demo
ui_step "View > Rendered" ui_command "Rendered"
ui_expect_log "Render worker ready: Cycles" "the AppImage's worker runs Cycles"
worker=$(grep -o "Render worker started (pid [0-9]*): .*" "$UI_LOG" | tail -1)
pid=$(echo "$worker" | sed 's/.*(pid \([0-9]*\)).*/\1/')
appdir=$(tr '\0' '\n' < "/proc/$(xdotool getwindowpid "$UI_WINDOW")/environ" | sed -n 's/^APPDIR=//p')
[ "${worker##*: }" = "$appdir/usr/bin/mitcad-render" ] || ui_fail "the worker is not the AppImage's: $worker"
for _ in $(seq 1 300); do
  grep -qE "Render view [0-9]+: $MITCAD_RENDER_SAMPLES samples in" "$UI_LOG" && break
  ui_crashed && ui_fail "the app crashed"
  sleep 0.2
done
grep -qE "Render view [0-9]+: $MITCAD_RENDER_SAMPLES samples in" "$UI_LOG" || ui_fail "the render did not finish"
grep -qE "Render view [0-9]+: first frame" "$UI_LOG" || ui_fail "no rendered frame shown"
loaded=$(grep -oE '/[^ ]+\.so[.0-9]*$' "/proc/$pid/maps" | sort -u)
while IFS= read -r library; do
  library_ok "$library" "$appdir" || ui_fail "the worker loaded $library"
done <<< "$loaded"
for library in libembree4 libOpenImageDenoise_device_cpu; do
  grep -q "^$appdir/usr/lib/$library" <<< "$loaded" || ui_fail "the worker did not load the AppImage's $library"
done
echo "ok   rendered ($(grep -oE "Render view [0-9]+: $MITCAD_RENDER_SAMPLES samples in .*" "$UI_LOG" | tail -1)), with the AppImage's libraries"
# The render device (mitcad#50): with a GPU build on a machine with a
# GPU, the automatic choice renders on it with the AppImage's kernels.
device=$(grep -o "Render device: .*" "$UI_LOG" | tail -1)
# The running AppImage's worker (section 1's extracted copy is gone).
# Only its "devices" count: "gpu_types" names CUDA in every CUDA build,
# also where the driver is missing (mitcad#5527).
worker_devices=$(env -i PATH=/usr/bin:/bin "$appdir/usr/bin/mitcad-render" --list-devices 2> /dev/null) || worker_devices='{}'
if python3 -c 'import json, sys; sys.exit(0 if any(d.get("type") == "CUDA" for d in json.loads(sys.argv[1]).get("devices", [])) else 1)' \
     "$worker_devices" 2> /dev/null; then
  [ "$CUBINS" -gt 0 ] || ui_fail "the worker has a CUDA device but the AppImage no kernels"
  grep -q "(CUDA) (asked for auto)" <<< "$device" || ui_fail "the AppImage's worker did not render on the GPU: $device"
fi
echo "ok   ${device:-no render device logged}"
# The GPU types a release renders on, listed on a machine without such a
# GPU too (mitcad#7165).
gpu_types=$(python3 -c 'import json, sys; print(" ".join(t["type"] for t in json.loads(sys.argv[1]).get("gpu_types", [])))' \
  "$worker_devices" 2> /dev/null) || gpu_types=""
if [ "$REQUIRE_CUDA" = 1 ]; then
  for type in CUDA HIP ONEAPI; do
    [[ " $gpu_types " == *" $type "* ]] || ui_fail "a release's worker does not list $type among its GPU types: $worker_devices"
  done
fi
echo "ok   the worker's GPU types: ${gpu_types:-none}"
ui_stop_app
unset MITCAD_RENDER_SAMPLES

echo "--- 2c. The bundled mitcad-cli for AI assistants (mitcad#1170)"
cli_version=$(cd "$WORK" && plain "$COPY" cli --version 2>&1) || ui_fail "MitCad.AppImage cli --version failed: $cli_version"
[ "$(head -1 <<< "$cli_version")" = "mitcad-cli $VERSION" ] ||
  ui_fail "MitCad.AppImage cli --version printed '$cli_version', not 'mitcad-cli $VERSION'"
[ "$(sed -n 's/^trial: channel \([^,]*\),.*/\1/p' <<< "$cli_version")" = "$TRIAL" ] ||
  ui_fail "mitcad-cli is not the same trial as MitCad: $cli_version"
echo "ok   cli --version: $(head -1 <<< "$cli_version")"
UI_GDB=0 UI_APP=$COPY ui_start_app --demo
ui_expect_log "MCP live instance:" "the AppImage's listener for assistants is up"
instance=$(grep -o "MCP live instance: [^ ]*" "$UI_LOG" | tail -1)
instance=${instance#MCP live instance: }
appdir=$(tr '\0' '\n' < "/proc/$(xdotool getwindowpid "$UI_WINDOW")/environ" | sed -n 's/^APPDIR=//p')
[ -n "$appdir" ] || ui_fail "MitCad runs without the AppImage's APPDIR"
# The chat panel's bridge, the mounted one (it serves only while MitCad runs).
ui_expect_log "Chat: bridge $(readlink -f "$appdir/usr/bin/mitcad-cli")" "the chat panel finds the AppImage's mitcad-cli"
ui_expect_log "Agent indicator: no agent" "the agent indicator accepts assistants"
ui_mark
ui_step "the agent indicator (Connect AI Assistant)" ui_click_logged "Agent indicator"
ui_expect_new "Agent indicator chose help.connect_assistant" "a click opens Connect AI Assistant"
ui_expect_new "Connect AI Assistant: bridge command: " "the dialog logs the command assistants register"
registered=$(grep -o "Connect AI Assistant: bridge command: .*" "$UI_LOG" | tail -1)
registered=${registered#Connect AI Assistant: bridge command: }
[ "$registered" = "$COPY cli mcp --connect" ] ||
  ui_fail "assistants would register '$registered', not the AppImage file with cli mcp --connect"
echo "ok   assistants register: $registered"
# That command, listing the live windows instead of connecting: a POSIX
# shell's words, as the dialog shows them. The window answers the listing's
# authenticated probe once it is idle (up to 30 s under load).
listed=""
for _ in $(seq 1 60); do
  listed=$(eval "${registered% mcp --connect} mcp --list-instances" 2>&1) &&
    grep -qF "\"instance\":\"$instance\"" <<< "$listed" && break
  listed="FAILED: $listed"
  sleep 0.5
done
[[ $listed != FAILED:* ]] || ui_fail "the registered command with mcp --list-instances does not list the running window $instance: $listed"
echo "ok   the registered command lists the running window $instance"
ui_focus_dialog '^Connect AI Assistant$'
ui_step "close Connect AI Assistant (Esc)" ui_key Escape
ui_stop_app

echo "--- 2d. The web browser component in the AppImage (mitcad#1654)"
if [ -z "$BROWSER" ]; then
  echo "note no web browser component to load (--browser, or a build with MITCAD_BROWSER_COMPONENT)"
else
  # Unpacked as a download is (BrowserComponentInstall), in a folder of
  # its own.
  browser_folder=$WORK/browser-component
  mkdir -p "$browser_folder"
  if [ -d "$BROWSER" ]; then
    cp -a "$BROWSER/." "$browser_folder/"
  else
    python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$BROWSER" "$browser_folder" ||
      ui_fail "could not unpack the web browser component $BROWSER"
    # zipfile keeps no permissions: the helper must run.
    chmod -R 755 "$browser_folder"
  fi
  browser_version=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' \
    "$browser_folder/component.json") || ui_fail "the web browser component has no component.json"
  if [ -d "$BROWSER" ]; then
    echo "note the build's component folder: its module and helper keep their debug information (only a package is stripped)"
  else
    # A package (tools/browser-package.sh, mitcad#1658): its module and
    # helper name no folder of the build machine, neither in debug
    # information nor in CEF's logging macros' file names.
    folders=("$ROOT" "$(cd "$ROOT" && pwd -P)")
    if [ -n "$BUILT" ] && [ -d "$(dirname "$BUILT")/.." ]; then
      build_folder=$(cd "$(dirname "$BUILT")/.." && pwd)
      folders+=("$build_folder" "$(cd "$build_folder" && pwd -P)")
      cef_root=$(sed -n 's/^MITCAD_CEF_ROOT:PATH=//p' "$build_folder/CMakeCache.txt" 2> /dev/null)
      if [ -n "$cef_root" ] && [ -d "$cef_root" ]; then
        folders+=("$cef_root" "$(cd "$cef_root" && pwd -P)")
      fi
    fi
    patterns=()
    for folder in "${folders[@]}"; do
      patterns+=(-e "$folder/")
    done
    for binary in mitcad-webbrowser.so mitcad-webbrowser-helper; do
      [ -f "$browser_folder/$binary" ] || ui_fail "the web browser component's package has no $binary"
      if found=$(strings -a "$browser_folder/$binary" | grep -F "${patterns[@]}"); then
        ui_fail "the package's $binary names the build machine's folders ($(wc -l <<< "$found" | tr -d ' ') strings, e.g. $(head -1 <<< "$found"))"
      fi
    done
    echo "ok   the package's module and helper name no build folder (${#folders[@]} folders looked for)"
  fi
  MITCAD_BROWSER_COMPONENT_DIR=$browser_folder MITCAD_BROWSER_COMPONENTS_DIR=$WORK/browser-components \
    MITCAD_WEB_PROFILE_DIR=$WORK/web-profile MITCAD_WEB_DOWNLOADS_DIR=$WORK/web-downloads \
    UI_GDB=0 UI_APP=$COPY ui_start_app --demo
  ui_mark
  ui_step "Insert > Component from Web" ui_command "Component from Web"
  for _ in $(seq 1 150); do
    grep -qE "Component from Web: (loaded|the browser module did not load)" "$UI_LOG" && break
    ui_crashed && ui_fail "the app crashed loading the web browser component"
    sleep 0.2
  done
  if grep -q "Component from Web: the browser module did not load" "$UI_LOG"; then
    ui_fail "the AppImage did not load the web browser component: $(grep -o 'the browser module did not load: .*' "$UI_LOG" | tail -1)"
  fi
  ui_expect_new "Component from Web: loaded $browser_folder/mitcad-webbrowser.so" \
    "the AppImage loads the component $browser_version from its folder" 30
  ui_expect_new "Component browser opened" "the browser window opens" 30
  pid=$(xdotool getwindowpid "$UI_WINDOW")
  appdir=$(tr '\0' '\n' < "/proc/$pid/environ" | sed -n 's/^APPDIR=//p')
  loaded=$(grep -oE '/[^ ]+\.so[.0-9]*$' "/proc/$pid/maps" | sort -u)
  while IFS= read -r library; do
    case $library in
      "$browser_folder"/*) ;;
      *) library_ok "$library" "$appdir" || ui_fail "MitCad with the web browser component loaded $library" ;;
    esac
  done <<< "$loaded"
  for library in mitcad-webbrowser.so libcef.so; do
    grep -qxF "$browser_folder/$library" <<< "$loaded" || ui_fail "$library is not the component folder's"
  done
  if glib=$(grep -E '/lib(glib|gobject|gio|gmodule|gthread)-2\.0\.so' <<< "$loaded" | grep -F "$appdir/"); then
    ui_fail "GLib loaded from the AppImage: $glib"
  fi
  twice=$(sed 's|.*/||' <<< "$loaded" | sort | uniq -d)
  [ -z "$twice" ] || ui_fail "libraries loaded from two places: $(echo $twice)"
  echo "ok   the module and libcef from the component's folder, GLib the system's ($(grep -m1 -oE '/[^ ]*libglib-2\.0\.so[.0-9]*' <<< "$loaded")), no library twice"
  ui_stop_app
fi

echo "--- 2e. The built-in woods' textures in the AppImage as a user runs it (mitcad#2358)"
# The AppImage file itself, with an empty environment: its mitcad-cli lists
# each built-in wood and panel with its three images loaded, those of
# core/model-base/textures (which section 1 found in the AppImage
# unchanged), and saves a design with a board in Wood - Birch, which names
# the look by its id and embeds no image.
looks=$(compgen -G "$ROOT/core/model-base/textures/*-color.jpg" | wc -l)
woods_script "$ROOT/core/model-base/textures" > "$WORK/woods.json" || ui_fail "could not write the built-in looks' script"
woods=$(cd "$WORK" && plain "$COPY" cli run "$WORK/woods.json" --save "$WORK/woods.mitcad" 2>&1) ||
  ui_fail "MitCad.AppImage cli run: the built-in looks have not their textures: $(tail -5 <<< "$woods")"
[ -s "$WORK/woods.mitcad" ] || ui_fail "MitCad.AppImage cli run saved no design"
echo "ok   MitCad.AppImage cli: the $looks built-in woods and panels with their three texture images each"
# The application draws the board with the texture (the view's log line,
# as tools/ui-wood-textures-test.sh checks in a build).
UI_GDB=0 UI_APP=$COPY ui_start_app --open "$WORK/woods.mitcad"
ui_expect_log "Opened $WORK/woods.mitcad" "the AppImage opened the design"
ui_expect_log "View textured body F1.b0: 1 textured looks" "the AppImage's view draws the board in Wood - Birch with its texture"
ui_stop_app

echo "--- 2f. A tapered Extrude of a reported design with the AppImage's mitcad-cli (mitcad#2881)"
# The reported outlines of GitHub mitcad/Mitcad#811 and #928, when the
# private test files have them (MITCAD_MITCAD_REPORTED, github-811/; never
# committed): tools/cli/taper-many-edges-reported-test.py --packaged runs
# `MitCad.AppImage cli` with an empty environment through a wrapper, on two
# outlines at 10 mm and 1 degree (two valid solids) and one outline at
# 100 mm, where the taper's walls meet and OCCT's face merge once ended the
# packaged process (an OCCT library calling the executable's throwing copy
# of gp_Dir's constructor, section 1's own-functions check): the preview and
# the Extrude build valid solids or fail with the taper's error in words,
# and the cli exits normally. Skipped without the design.
{
  echo '#!/bin/bash'
  printf 'exec env -i DISPLAY=%q HOME=%q PATH=/usr/bin:/bin MITCAD_NO_UPDATE_CHECK=1 TMPDIR=%q' \
    "$DISPLAY" "$WORK/home" "$TMPDIR"
  if [ -n "${APPIMAGE_EXTRACT_AND_RUN:-}" ]; then printf ' APPIMAGE_EXTRACT_AND_RUN=1'; fi
  printf ' %q cli "$@"\n' "$COPY"
} > "$WORK/packaged-cli"
chmod 755 "$WORK/packaged-cli"
if taper=$(PYTHONDONTWRITEBYTECODE=1 python3 "$ROOT/tools/cli/taper-many-edges-reported-test.py" \
  --cli "$WORK/packaged-cli" --work "$WORK/taper" --packaged 2>&1); then
  grep -E '^ok|skipped' <<< "$taper" | sed 's/^/     /'
  echo "ok   MitCad.AppImage cli: the reported tapered Extrudes build or fail in words, the cli goes on"
else
  ui_fail "MitCad.AppImage cli: the tapered Extrude of the reported design: $(tail -5 <<< "$taper")"
fi

echo "--- 3. The AppImage updates itself"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 2 -subj /CN=localhost \
  -addext "subjectAltName=IP:127.0.0.1,DNS:localhost" -keyout "$WORK/key.pem" -out "$WORK/cert.pem" \
  > /dev/null 2>&1 || ui_fail "openssl could not make a certificate"
SEED=$(openssl rand -hex 32)
PUBLIC=$(MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" public-key) || ui_fail "no public key"
mkdir -p "$WWW/release"
python3 "$ROOT/tools/update-test-server.py" "$WWW" "$WORK/cert.pem" "$WORK/key.pem" "$WORK/requests.log" \
  "$WORK/port" &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/port" ] && break
  sleep 0.1
done
[ -s "$WORK/port" ] || ui_fail "the HTTPS server did not start"
BASE=https://127.0.0.1:$(cat "$WORK/port")
asset=Mitcad-$VERSION-$ASSET_ARCH.AppImage
cp "$IMAGE" "$WWW/release/$asset"
MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" manifest --version "$VERSION" --date 2026-10-06 \
  --notes "$BASE/release/notes.html" --asset "$PLATFORM" "$WWW/release/$asset" "$BASE/release/$asset" \
  --out "$WWW/release/update-manifest.json" > /dev/null || ui_fail "mitcad-release could not sign the AppImage"
echo "ok   the AppImage signed as $PLATFORM with a key made for the test"

export MITCAD_UPDATE_URL=$BASE/release/update-manifest.json
export MITCAD_UPDATE_TEST_KEY=$PUBLIC MITCAD_UPDATE_TEST_CA=$WORK/cert.pem MITCAD_TEST_VERSION=0.0.0
unset MITCAD_NO_UPDATE_CHECK
if [ -n "$TRIAL" ]; then
  # A trial's updates come from its channel in MitCad Cloud, never from the
  # tests' server; checks off, as it would ask the service.
  MITCAD_NO_UPDATE_CHECK=1 UI_GDB=0 UI_APP=$COPY ui_start_app
  ui_expect_log "Updates: MitCad $VERSION for $PLATFORM, the AppImage $COPY" "its own version, not MITCAD_TEST_VERSION"
  ui_expect_log "Update source: the trial channel $TRIAL, " "its channel"
  ui_expect_log "Update source: a trial version ignores MITCAD_UPDATE_URL, MITCAD_UPDATE_TEST_KEY, MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION" \
    "a trial ignores the update tests' variables"
  [ -s "$WORK/requests.log" ] && ui_fail "requests to the test's server: $(cat "$WORK/requests.log")"
  echo "ok   no request to the test's server"
  ui_stop_app
  ui_finish "AppImage test (a trial version)"
  exit 0
fi
if [ -z "$HOOKS" ]; then
  # No build folder: the AppImage's log says whether it reads the variables
  # (checks off, its source is logged anyway).
  MITCAD_NO_UPDATE_CHECK=1 UI_GDB=0 UI_APP=$COPY ui_start_app
  ui_expect_log "Update source: " "the AppImage logs where its updates come from"
  if grep -qF "Update source: this test build reads" "$UI_LOG"; then HOOKS=ON; else HOOKS=OFF; fi
  ui_stop_app
  echo "note no build folder given: the AppImage's test hooks are $HOOKS by its own log"
fi
# A release (--require-cuda or its build's CUDA requirement) never has them.
[ "$REQUIRE_CUDA" = 1 ] && [ "$HOOKS" = ON ] &&
  ui_fail "a release's AppImage reads the update tests' variables (configure it with -DMITCAD_UPDATE_TEST_HOOKS=OFF)"
# The system's OpenSSL configuration (mitcad#1208): one that the bundled
# OpenSSL cannot load (an option it does not know, as the
# rh-allow-sha1-signatures of openSUSE's crypto policy) gives way to the
# AppImage's own, with one log line, and the check's TLS works; one that
# loads is used, without the fallback. OPENSSL_CONF stands for the system's
# file. Each run has settings of its own, so that the update run below
# still checks (once a day). A release's AppImage (its checks off) shows
# the log lines only.
if [ -n "$BUNDLED_TLS" ]; then
  cat > "$WORK/unknown-option.cnf" << 'CNF'
openssl_conf = test_init
[test_init]
alg_section = test_evp
[test_evp]
mitcad-test-unknown-option = yes
CNF
  cat > "$WORK/valid.cnf" << 'CNF'
openssl_conf = test_init
[test_init]
ssl_conf = test_ssl
[test_ssl]
system_default = test_tls
[test_tls]
MinProtocol = TLSv1.2
CNF
  for config in unknown-option valid; do
    mkdir -p "$WORK/tls-$config"
    if [ "$HOOKS" = ON ]; then
      OPENSSL_CONF=$WORK/$config.cnf XDG_CONFIG_HOME=$WORK/tls-$config UI_GDB=0 UI_APP=$COPY ui_start_app
    else
      MITCAD_NO_UPDATE_CHECK=1 OPENSSL_CONF=$WORK/$config.cnf XDG_CONFIG_HOME=$WORK/tls-$config UI_GDB=0 UI_APP=$COPY \
        ui_start_app
    fi
    if [ "$config" = valid ]; then
      ui_expect_log "TLS: the system's OpenSSL configuration loads; the AppImage's OpenSSL uses it" \
        "an OpenSSL configuration that loads is used"
      grep -qF "TLS: the system's OpenSSL configuration failed to load" "$UI_LOG" &&
        ui_fail "the AppImage fell back from an OpenSSL configuration that loads"
    else
      ui_expect_log "TLS: the system's OpenSSL configuration failed to load (error:" \
        "an OpenSSL configuration with an unknown option does not load"
      grep -qE "TLS: the system's OpenSSL configuration failed to load \(.*unknown option.*\); using the AppImage's own" \
        "$UI_LOG" || ui_fail "the fallback's log line does not name the unknown option"
      [ "$(grep -c "TLS: the system's OpenSSL configuration failed to load" "$UI_LOG")" = 1 ] ||
        ui_fail "the fallback is not logged once"
      grep -qF "TLS: the AppImage's own OpenSSL configuration" "$UI_LOG" && ui_fail "the AppImage's own configuration did not load"
    fi
    if [ "$HOOKS" = ON ]; then
      ui_expect_log "Update check: TLS $BUNDLED_TLS (openssl backend)" "with the $config configuration, TLS is the bundled $BUNDLED_TLS"
      ui_expect_log "Update notice (offer): MitCad $VERSION is available (this is 0.0.0)." \
        "with the $config configuration, the check reaches the release server over TLS"
    fi
    ui_stop_app
  done
fi
if [ "$HOOKS" = OFF ]; then
  # A release's AppImage (mitcad#921): its check would go to GitHub, so
  # checks off; its source is logged anyway.
  MITCAD_NO_UPDATE_CHECK=1 UI_GDB=0 UI_APP=$COPY ui_start_app
  ui_expect_log "Updates: MitCad $VERSION for $PLATFORM, the AppImage $COPY" "its own version, not MITCAD_TEST_VERSION"
  ui_expect_log "Update source: manifest at https://github.com/mitcad/Mitcad/releases/latest/download/update-manifest.json, releases at https://api.github.com/repos/mitcad/Mitcad/releases?per_page=20, " \
    "GitHub's addresses, not MITCAD_UPDATE_URL"
  ui_expect_log "Update source: this build ignores MITCAD_UPDATE_URL, MITCAD_UPDATE_TEST_KEY, MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION (MITCAD_UPDATE_TEST_HOOKS off)" \
    "a release ignores the update tests' variables"
  grep -qE "and the test key|test certificate" "$UI_LOG" && ui_fail "the AppImage took the test's key or certificate"
  echo "ok   the built-in key only, no test certificate"
  sleep 4
  [ -s "$WORK/requests.log" ] && ui_fail "requests to the test's server: $(cat "$WORK/requests.log")"
  echo "ok   no request to the test's server"
  ui_stop_app
  ui_finish "AppImage test (a release build: the update tests' variables ignored)"
  exit 0
fi
inode=$(stat -c %i "$COPY")
UI_GDB=0 UI_APP=$COPY ui_start_app
ui_expect_log "Updates: MitCad 0.0.0 for $PLATFORM, the AppImage $COPY" "the AppImage can update itself"
ui_expect_log "Update source: this test build reads MITCAD_UPDATE_URL, MITCAD_UPDATE_TEST_KEY, MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION (MITCAD_UPDATE_TEST_HOOKS)" \
  "a test build reads the update tests' variables"
ui_expect_log "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). MitCad checks for updates once a day; Tools › Preferences turns that off. [Release Notes, Install, Skip This Version, Later]" \
  "the notice offers Install"
OLD=$(xdotool getwindowpid "$UI_WINDOW")
# The TLS of the check (mitcad#954): the bundled OpenSSL, libssl and
# libcrypto both from the AppImage's usr/lib and no other; without one,
# both from one system folder.
if [ -n "$BUNDLED_TLS" ]; then
  ui_expect_log "Update check: TLS $BUNDLED_TLS (openssl backend)" "the update check's TLS is the bundled $BUNDLED_TLS"
else
  ui_expect_log "Update check: TLS OpenSSL " "the update check's TLS is the system's OpenSSL"
fi
appdir=$(tr '\0' '\n' < "/proc/$OLD/environ" | sed -n 's/^APPDIR=//p')
openssl_loaded=$(grep -oE '/[^ ]+/lib(ssl|crypto)\.so[.0-9]*$' "/proc/$OLD/maps" | sort -u)
for library in libssl.so.3 libcrypto.so.3; do
  grep -q "/$library\$" <<< "$openssl_loaded" || ui_fail "Mitcad has not loaded $library: $(echo $openssl_loaded)"
done
if [ -n "$BUNDLED_TLS" ]; then
  [ "$openssl_loaded" = "$(printf '%s\n' "$appdir/usr/lib/libcrypto.so.3" "$appdir/usr/lib/libssl.so.3")" ] ||
    ui_fail "Mitcad's OpenSSL is not only the AppImage's: $(echo $openssl_loaded)"
else
  [ "$(dirname $openssl_loaded | sort -u | wc -l)" = 1 ] ||
    ui_fail "Mitcad's libssl and libcrypto come from different folders: $(echo $openssl_loaded)"
fi
echo "ok   libssl and libcrypto loaded from $(dirname $openssl_loaded | sort -u)"
ui_mark
ui_key alt+i
ui_expect_new "Update verified: $APPS/.Mitcad.AppImage.update" "the download is verified" 30
ui_expect_new "Update staged: 0.0.0 -> $VERSION" "the update waits for Mitcad to quit"
for _ in $(seq 1 100); do
  kill -0 "$OLD" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$OLD" 2> /dev/null && ui_fail "Mitcad did not quit"
ui_expect_new "Update: replaced $COPY" "the AppImage replaced once Mitcad quit"
ui_expect_new "Update installed: 0.0.0 -> $VERSION" "the new AppImage reports the update" 30
ui_expect_new "Update notice (message): MitCad was updated to $VERSION. [Close]" "and tells the user"
cmp -s "$COPY" "$WWW/release/$asset" || ui_fail "the AppImage is not the release's"
[ "$(stat -c %i "$COPY")" != "$inode" ] || ui_fail "the AppImage was not replaced"
[ -x "$COPY" ] || ui_fail "the new AppImage is not executable"
[ -e "$APPS/.Mitcad.AppImage.update" ] && ui_fail "the download is left"
grep -q "^GET /release/$asset " "$WORK/requests.log" || ui_fail "the AppImage was not downloaded"
# The new process is the AppImage's own, no child of this script.
UI_WINDOW=""
for _ in $(seq 1 100); do
  UI_WINDOW=$(xdotool search --onlyvisible --name ' - MitCad [^ ]+$' 2> /dev/null | head -1)
  [ -n "$UI_WINDOW" ] && break
  sleep 0.2
done
[ -n "$UI_WINDOW" ] || ui_fail "the new Mitcad shows no window"
UI_RUNNER=$(xdotool getwindowpid "$UI_WINDOW")
[ -n "$UI_RUNNER" ] && [ "$UI_RUNNER" != "$OLD" ] || ui_fail "no new process"
tr '\0' '\n' < "/proc/$UI_RUNNER/environ" | grep -qx "APPIMAGE=$COPY" || ui_fail "the new Mitcad is not the AppImage"
echo "ok   the new file, executable, started as the AppImage"
ui_stop_app

ui_finish "AppImage test"
