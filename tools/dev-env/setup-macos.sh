#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Installs the per-user Mitcad toolchain with pinned versions on macOS:
# CMake, Ninja, ccache, sccache, Rust, cargo-deny, vcpkg and Qt, builds the
# render worker's libraries (build-cycles-macos.sh) and writes CMakeUserPresets.json for
# this checkout. Meant for the isolated macOS
# arm64 build VM (UTM or lume on Apple's Virtualization.framework); never run
# it on the host. Run as the developer, not as root, after
# tools/dev-env/sync-to-mac.sh has copied the working tree.
# Use --compiler-caches-only to install just ccache and sccache, without
# bootstrapping the remaining toolchain or changing shell files and presets.
# Use --toolchain-only to install the toolchain (through vcpkg and Qt) without
# the web browser component's CEF, the render worker's libraries, the shell
# profile's MITCAD_CEF_ROOT and CMakeUserPresets.json: the separate jobs of
# the Intel Mac build (.github/workflows/macos-intel.yml) install those
# themselves.
#
# Intel Macs (x86_64, mitcad#2994) are a separate build: the same steps
# with the x86_64 archives of the same releases (versions.sh), and the user
# preset inherits macos-x64-debug instead of macos-debug.
#
# CMake, Ninja and the compiler caches come from upstream release archives
# into ~/.local, not from Homebrew. The archives are checked against the SHA-256 pins in
# versions.sh; while a pin is empty the script stops, unless MITCAD_SKIP_HASH=1
# accepts the unverified download.
#
# Needs Xcode Command Line Tools (xcode-select --install); on Apple Silicon
# also Apple's Metal compiler/linker (standalone Metal toolchain or Xcode)
# for OIDN denoising.
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/dev-env/versions.sh
. "$SCRIPT_DIR/versions.sh"

REPO=$(cd "$SCRIPT_DIR/../.." && pwd)

# Install only the pinned cache tools without touching other dependencies,
# presets, the shell configuration or the render-worker libraries.
COMPILER_CACHES_ONLY=0
TOOLCHAIN_ONLY=0
if [ "$#" -gt 0 ]; then
  if [ "$#" -ne 1 ]; then
    echo "Usage: $0 [--compiler-caches-only | --toolchain-only]" >&2
    exit 2
  fi
  case "$1" in
    --compiler-caches-only) COMPILER_CACHES_ONLY=1 ;;
    --toolchain-only) TOOLCHAIN_ONLY=1 ;;
    *)
      echo "Usage: $0 [--compiler-caches-only | --toolchain-only]" >&2
      exit 2
      ;;
  esac
fi

if [ "$(id -u)" = 0 ]; then
  echo "Run as the developer user, not root." >&2
  exit 1
fi
if [ "$(uname -s)" != Darwin ]; then
  echo "This script is for macOS; use setup-user.sh on Linux." >&2
  exit 1
fi
# The architecture's downloads: Apple Silicon (arm64) or an Intel Mac
# (x86_64, the separate build of mitcad#2994).
case "$(uname -m)" in
  arm64)
    RUST_HOST=aarch64-apple-darwin
    SCCACHE_MACOS_SHA256=$SCCACHE_MACOS_ARM64_SHA256
    PYTHON_MAC_ARCH_SHA256=$PYTHON_MAC_SHA256
    USER_PRESET_BASE=macos-debug
    ;;
  x86_64)
    RUST_HOST=x86_64-apple-darwin
    SCCACHE_MACOS_SHA256=$SCCACHE_MACOS_X86_64_SHA256
    PYTHON_MAC_ARCH_SHA256=$PYTHON_MAC_X86_64_SHA256
    USER_PRESET_BASE=macos-x64-debug
    ;;
  *)
    echo "This script is for Apple Silicon (arm64) or Intel (x86_64) Macs; found $(uname -m)." >&2
    exit 1
    ;;
esac

# Downloads and intermediates stay under $HOME (not /tmp).
WORK="$HOME/.cache/mitcad-setup"
mkdir -p "$WORK" "$HOME/.local/bin"
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

# Fetches a URL into $WORK and checks it against a SHA-256 pin. An empty pin
# is an error unless MITCAD_SKIP_HASH=1.
download() {
  local url=$1 expected=$2 file="$WORK/$(basename "$1")" actual
  curl --proto '=https' --tlsv1.2 -fsSL -o "$file" "$url"
  if [ -n "$expected" ]; then
    actual=$(shasum -a 256 "$file" | cut -d ' ' -f 1)
    if [ "$actual" != "$expected" ]; then
      echo "SHA-256 mismatch for $url" >&2
      echo "  expected $expected" >&2
      echo "  got      $actual" >&2
      rm -f "$file"
      exit 1
    fi
  elif [ "${MITCAD_SKIP_HASH:-}" = 1 ]; then
    echo "WARNING: $(basename "$file") is not verified (MITCAD_SKIP_HASH=1); sha256 $(shasum -a 256 "$file" | cut -d ' ' -f 1)" >&2
  else
    echo "No SHA-256 pin for $url in tools/dev-env/versions.sh." >&2
    echo "Fill it in from upstream, or set MITCAD_SKIP_HASH=1 to accept the download unverified." >&2
    rm -f "$file"
    exit 1
  fi
  printf '%s\n' "$file"
}

install_compiler_caches() {
  local archive
  echo "== ccache $CCACHE_MACOS_VERSION"
  if [ "$("$HOME/.local/bin/ccache" --version 2> /dev/null | sed -n '1p' || true)" != "ccache version $CCACHE_MACOS_VERSION" ]; then
    archive=$(download \
      "https://github.com/ccache/ccache/releases/download/v$CCACHE_MACOS_VERSION/ccache-$CCACHE_MACOS_VERSION-darwin.tar.gz" \
      "$CCACHE_MACOS_SHA256")
    rm -rf "$WORK/ccache-extract"
    mkdir -p "$WORK/ccache-extract"
    tar -xzf "$archive" -C "$WORK/ccache-extract"
    install -m 755 "$WORK/ccache-extract/ccache-$CCACHE_MACOS_VERSION-darwin/ccache" "$HOME/.local/bin/ccache"
    rm -rf "$WORK/ccache-extract" "$archive"
  fi
  ccache --version | sed -n '1p'
  # Room for OCCT's objects from vcpkg's port builds beside MitCad's own;
  # a limit the user set already is kept.
  if ccache --show-config | grep -q '^(default) max_size '; then
    ccache --set-config "max_size=$CCACHE_MAX_SIZE"
  fi

  echo "== sccache $SCCACHE_MACOS_VERSION"
  if [ "$("$HOME/.local/bin/sccache" --version 2> /dev/null || true)" != "sccache $SCCACHE_MACOS_VERSION" ]; then
    archive=$(download \
      "https://github.com/mozilla/sccache/releases/download/v$SCCACHE_MACOS_VERSION/sccache-v$SCCACHE_MACOS_VERSION-$RUST_HOST.tar.gz" \
      "$SCCACHE_MACOS_SHA256")
    rm -rf "$WORK/sccache-extract"
    mkdir -p "$WORK/sccache-extract"
    tar -xzf "$archive" -C "$WORK/sccache-extract"
    install -m 755 "$WORK/sccache-extract/sccache-v$SCCACHE_MACOS_VERSION-$RUST_HOST/sccache" "$HOME/.local/bin/sccache"
    rm -rf "$WORK/sccache-extract" "$archive"
  fi
  sccache --version
}

if [ "$COMPILER_CACHES_ONLY" = 1 ]; then
  install_compiler_caches
  echo "Done. Compiler caches installed in $HOME/.local/bin; keep it on PATH."
  exit 0
fi

echo "== Xcode Command Line Tools"
if ! xcode-select -p > /dev/null 2>&1 || ! xcrun --find clang > /dev/null 2>&1; then
  echo "The Xcode Command Line Tools are missing. Install them in the guest with" >&2
  echo "  xcode-select --install" >&2
  echo "and run this script again." >&2
  exit 1
fi
xcode-select -p
clang --version | head -n 1

echo "== CMake $CMAKE_VERSION"
if ! cmake --version 2> /dev/null | head -n 1 | grep -q "$CMAKE_VERSION"; then
  archive=$(download \
    "https://github.com/Kitware/CMake/releases/download/v$CMAKE_VERSION/cmake-$CMAKE_VERSION-macos-universal.tar.gz" \
    "$CMAKE_MACOS_SHA256")
  rm -rf "$HOME/.local/cmake-$CMAKE_VERSION" "$WORK/cmake-extract"
  mkdir -p "$WORK/cmake-extract"
  tar -xzf "$archive" -C "$WORK/cmake-extract"
  mv "$WORK/cmake-extract/cmake-$CMAKE_VERSION-macos-universal" "$HOME/.local/cmake-$CMAKE_VERSION"
  for tool in cmake ctest cpack; do
    ln -sf "$HOME/.local/cmake-$CMAKE_VERSION/CMake.app/Contents/bin/$tool" "$HOME/.local/bin/$tool"
  done
  rm -rf "$WORK/cmake-extract" "$archive"
fi
cmake --version | head -n 1

echo "== Ninja $NINJA_VERSION"
if [ "$(ninja --version 2> /dev/null || true)" != "$NINJA_VERSION" ]; then
  archive=$(download \
    "https://github.com/ninja-build/ninja/releases/download/v$NINJA_VERSION/ninja-mac.zip" \
    "$NINJA_MAC_SHA256")
  rm -rf "$WORK/ninja-extract"
  mkdir -p "$WORK/ninja-extract"
  unzip -q -o "$archive" -d "$WORK/ninja-extract"
  install -m 755 "$WORK/ninja-extract/ninja" "$HOME/.local/bin/ninja"
  rm -rf "$WORK/ninja-extract" "$archive"
fi
echo "ninja $(ninja --version)"

install_compiler_caches

# vcpkg's ports fix up their .pc files with a pkg-config from the system,
# which macOS lacks: pkgconf, built from its release archive.
echo "== pkgconf $PKGCONF_VERSION"
if [ "$(pkg-config --version 2> /dev/null || true)" != "$PKGCONF_VERSION" ]; then
  archive=$(download \
    "https://distfiles.ariadne.space/pkgconf/pkgconf-$PKGCONF_VERSION.tar.xz" \
    "$PKGCONF_SHA256")
  rm -rf "$WORK/pkgconf-extract"
  mkdir -p "$WORK/pkgconf-extract"
  tar -xJf "$archive" -C "$WORK/pkgconf-extract"
  (cd "$WORK/pkgconf-extract/pkgconf-$PKGCONF_VERSION" &&
    ./configure --quiet --prefix="$HOME/.local/pkgconf-$PKGCONF_VERSION" &&
    make --quiet -j "$(sysctl -n hw.ncpu)" && make --quiet install) > /dev/null
  ln -sf "$HOME/.local/pkgconf-$PKGCONF_VERSION/bin/pkgconf" "$HOME/.local/bin/pkg-config"
  rm -rf "$WORK/pkgconf-extract" "$archive"
fi
echo "pkg-config $(pkg-config --version)"

# The Command Line Tools' python3 is too old for aqtinstall's dependencies,
# so aqtinstall runs on a standalone CPython build kept apart in ~/.local.
PYTHON_HOME="$HOME/.local/python-$PYTHON_VERSION"
echo "== Python $PYTHON_VERSION"
if [ ! -x "$PYTHON_HOME/bin/python3" ]; then
  archive=$(download \
    "https://github.com/astral-sh/python-build-standalone/releases/download/$PYTHON_BUILD/cpython-$PYTHON_VERSION%2B$PYTHON_BUILD-$RUST_HOST-install_only.tar.gz" \
    "$PYTHON_MAC_ARCH_SHA256")
  rm -rf "$PYTHON_HOME" "$WORK/python-extract"
  mkdir -p "$WORK/python-extract"
  tar -xzf "$archive" -C "$WORK/python-extract"
  mv "$WORK/python-extract/python" "$PYTHON_HOME"
  rm -rf "$WORK/python-extract" "$archive"
fi
"$PYTHON_HOME/bin/python3" --version

# Non-interactive ssh commands (the sync and build steps) run zsh without a
# login shell, which reads only ~/.zshenv.
echo "== PATH in ~/.zshenv"
if ! grep -q '# mitcad toolchain' "$HOME/.zshenv" 2> /dev/null; then
  {
    echo ""
    echo "# mitcad toolchain"
    echo 'export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"'
  } >> "$HOME/.zshenv"
fi

# The toolchain pinned in rust-toolchain.toml, with its components, so that
# rustup has nothing to download during builds and tests.
RUST_TOOLCHAIN=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$REPO/rust-toolchain.toml")
RUST_COMPONENTS=$(sed -n 's/^components *= *\[\(.*\)\]/\1/p' "$REPO/rust-toolchain.toml" | tr -d '" ')

echo "== Rust $RUST_TOOLCHAIN ($RUST_COMPONENTS)"
if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --no-modify-path --profile minimal --default-toolchain "$RUST_TOOLCHAIN"
fi
# shellcheck source=/dev/null
. "$HOME/.cargo/env"
rustup toolchain install "$RUST_TOOLCHAIN" --profile minimal --component "$RUST_COMPONENTS" \
  --no-self-update
rustc "+$RUST_TOOLCHAIN" --version

# The licence check's tool (tools/check-dependencies.sh); the build jobs of
# --toolchain-only run no licence check and leave it out.
if [ "$TOOLCHAIN_ONLY" = 0 ]; then
  echo "== cargo-deny $CARGO_DENY_VERSION"
  if ! cargo deny --version 2> /dev/null | grep -q "$CARGO_DENY_VERSION"; then
    cargo "+$RUST_TOOLCHAIN" install cargo-deny --version "$CARGO_DENY_VERSION" --locked
  fi
fi

echo "== vcpkg at $VCPKG_COMMIT"
if [ ! -d "$HOME/vcpkg/.git" ]; then
  git clone --quiet https://github.com/microsoft/vcpkg "$HOME/vcpkg"
fi
git -C "$HOME/vcpkg" fetch --quiet origin
git -C "$HOME/vcpkg" checkout --quiet "$VCPKG_COMMIT"
"$HOME/vcpkg/bootstrap-vcpkg.sh" -disableMetrics > /dev/null

# aqtinstall's Qt for macOS (clang_64) lands in ~/Qt/<version>/macos.
echo "== Qt $QT_VERSION"
if [ ! -d "$HOME/Qt/$QT_VERSION/macos" ]; then
  rm -rf "$HOME/tools/aqt"
  "$PYTHON_HOME/bin/python3" -m venv "$HOME/tools/aqt"
  "$HOME/tools/aqt/bin/pip" install --quiet "$AQT_SPEC"
  (cd "$WORK" && "$HOME/tools/aqt/bin/aqt" install-qt mac desktop "$QT_VERSION" clang_64 \
    -O "$HOME/Qt" > /dev/null)
fi
# The chat's WebP and PDF references (mitcad#3550): Qt's WebP image plugin
# (qtimageformats) and Qt PDF (qtpdf), added to an installation made
# before them as well (aqt's --noarchives: the modules alone).
if [ ! -d "$HOME/Qt/$QT_VERSION/macos/lib/QtPdf.framework" ] || \
   ! ls "$HOME/Qt/$QT_VERSION/macos/plugins/imageformats/"*qwebp* > /dev/null 2>&1; then
  if [ ! -x "$HOME/tools/aqt/bin/aqt" ]; then
    "$PYTHON_HOME/bin/python3" -m venv "$HOME/tools/aqt"
    "$HOME/tools/aqt/bin/pip" install --quiet "$AQT_SPEC"
  fi
  (cd "$WORK" && "$HOME/tools/aqt/bin/aqt" install-qt mac desktop "$QT_VERSION" clang_64 \
    -m qtimageformats qtpdf --noarchives -O "$HOME/Qt" > /dev/null)
fi
# The interface languages (mitcad#1460) need Qt's Linguist tools (lrelease,
# lupdate) and Qt's translations (qtbase_<code>.qm), which aqt's base
# install has (qttools, qttranslations).
for file in bin/lrelease bin/lupdate translations/qtbase_fi.qm translations/qtbase_it.qm translations/qtbase_ja.qm translations/qtbase_zh_CN.qm translations/qtbase_uk.qm translations/qtbase_pt_BR.qm translations/qtbase_es.qm translations/qtbase_de.qm translations/qtbase_fr.qm translations/qtbase_pl.qm translations/qtbase_hu.qm translations/qtbase_cs.qm translations/qtbase_ko.qm translations/qtbase_bg.qm translations/qtbase_hr.qm translations/qtbase_nl.qm translations/qtbase_lv.qm translations/qt_lt.qm translations/qtbase_sv.qm translations/qtbase_sk.qm translations/qt_sl.qm translations/qtbase_da.qm translations/qtbase_tr.qm; do
  [ -e "$HOME/Qt/$QT_VERSION/macos/$file" ] || { echo "Qt $QT_VERSION has no $file" >&2; exit 1; }
done
# Qt's macOS binaries are universal: the same Qt serves both builds, and an
# Intel Mac's build needs its x86_64 slice (mitcad#2994).
qt_archs=$(lipo -archs "$HOME/Qt/$QT_VERSION/macos/lib/QtCore.framework/QtCore")
case " $qt_archs " in
  *" $(uname -m) "*) echo "Qt $QT_VERSION architectures: $qt_archs" ;;
  *) echo "Qt $QT_VERSION's QtCore has no $(uname -m) slice (architectures: $qt_archs)" >&2; exit 1 ;;
esac
if [ "$TOOLCHAIN_ONLY" = 1 ]; then
  echo "Done (--toolchain-only): no CEF, render worker libraries, shell profile entry or user presets."
  exit 0
fi
# The Chromium Embedded Framework of the web browser component (Insert >
# Component from Web, mitcad#1579): the pinned distribution, named in the
# login profile as MITCAD_CEF_ROOT, which the build reads.
echo "== CEF $CEF_VERSION"
CEF_ROOT=$("$SCRIPT_DIR/fetch-cef.sh")
touch "$HOME/.zprofile"
grep -v '^export MITCAD_CEF_ROOT=' "$HOME/.zprofile" > "$HOME/.zprofile.mitcad" || true
mv "$HOME/.zprofile.mitcad" "$HOME/.zprofile"
echo "export MITCAD_CEF_ROOT=\"$CEF_ROOT\"" >> "$HOME/.zprofile"

echo "== mosquitto (a test tool)"
# The MQTT broker of the live updates' tests (mitcad#89); they start their
# own and skip without it. From Homebrew when it is there, not as a service.
if command -v mosquitto > /dev/null 2>&1 || [ -x /opt/homebrew/sbin/mosquitto ]; then
  echo "mosquitto is installed"
elif command -v brew > /dev/null 2>&1; then
  brew install mosquitto
else
  echo "Homebrew is missing: the tests against mosquitto are skipped (brew install mosquitto)"
fi

# Every build has the render worker (docs/rendering.md "macOS"): Cycles
# and Open Image Denoise, built once outside the build folders; re-running
# skips what is done.
echo "== The render worker's libraries (build-cycles-macos.sh)"
"$SCRIPT_DIR/build-cycles-macos.sh"

echo "== CMakeUserPresets.json"
if [ ! -f "$REPO/CMakeUserPresets.json" ]; then
  cat > "$REPO/CMakeUserPresets.json" << EOF
{
  "version": 6,
  "configurePresets": [
    {
      "name": "dev",
      "displayName": "macOS Debug (local toolchain)",
      "inherits": "$USER_PRESET_BASE",
      "environment": {
        "VCPKG_ROOT": "\$penv{HOME}/vcpkg",
        "QT_ROOT_DIR": "\$penv{HOME}/Qt/$QT_VERSION/macos"
      }
    }
  ],
  "buildPresets": [{ "name": "dev", "configurePreset": "dev" }],
  "testPresets": [
    { "name": "dev", "configurePreset": "dev", "output": { "outputOnFailure": true } }
  ]
}
EOF
fi

echo "Done. Build with: cmake --preset dev && cmake --build --preset dev && ctest --preset dev"
