#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/update app/WindowManager.cpp app/MainWindowDocks.cpp app/MainWindowStart.cpp
# check-all sources: app/framework/DockState.cpp app/framework/DockState.hpp app/framework/WindowPlace.cpp
# check-all sources: app/framework/FloatingPanelWindow.cpp app/framework/TestDriverDocks.cpp
# check-all sources: tools/update-test-server.py tools/ui-scripts/update-keeps-panels.mitcad-ui
# check-all sources: tools/ui-scripts/update-keeps-panels-restart.mitcad-ui
# The Docked layout's floating panels over an update installed from the app
# (mitcad#6947, GitHub mitcad/Mitcad#1972), on two screens side by side:
#   1. tools/ui-scripts/update-keeps-panels.mitcad-ui: the Browser, the
#      Command panel, the Timeline and the Chat panel floated on the right
#      screen in the design window worked in, a second design window's
#      docked; Install. A per-user AppImage (a script that stands for one,
#      as in tools/ui-update-test.sh) is replaced and started again. The
#      arrangement saved as the update closes the windows is the one of the
#      window worked in (it was the last closed window's: docked), and the
#      new MitCad restores it with nothing docked.
#   2. The new MitCad, on its Start page, which hides the panels, quit with
#      Ctrl+Q: the same places saved.
#   3. tools/ui-scripts/update-keeps-panels-restart.mitcad-ui: started
#      again and the page left, the panels float at those places.
# What a window manager does to a hidden panel's window (it moves it to its
# frame's corner; there is none on Xvfb) is in
# app/tests/floating_panel_restore.cpp.
#
# Runs headless on Xvfb (see ui-test-lib.sh); needs python3, openssl and
# xrandr, and is skipped (exit 0, a "skipped: xrandr missing" line) where
# xrandr is not installed, as tools/ui-orbit-screens-test.sh is.
# Usage: tools/ui-update-keeps-panels-test.sh
set -uo pipefail

if ! command -v xrandr > /dev/null; then
  echo "skipped: xrandr missing (apt-get install x11-xserver-utils); the two screens cannot be set up"
  exit 0
fi

# Two screens' width, split below.
UI_SCREEN_WIDTH=3200
UI_SCALE=1
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
ui_layout_only docked "the Docked layout's floating panels over an update"
REAL_APP=$UI_APP
RELEASE_TOOL=${UI_RELEASE_TOOL:-$(dirname "$REAL_APP")/../core/mitcad-release}
CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-update-keeps-panels.XXXXXX") || exit 2
SERVER=""
cleanup() {
  ui_cleanup
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  rm -rf -- "${work:?}"
}
trap cleanup EXIT

for tool in python3 openssl; do
  command -v "$tool" > /dev/null || { ui_fail "$tool is required"; exit 1; }
done
if [ "$(ui_update_test_hooks "$REAL_APP")" = OFF ]; then
  echo "skipped: the update's steps need a test build (-DMITCAD_UPDATE_TEST_HOOKS=ON, the debug presets)"
  exit 0
fi
if ! grep -qE '^[0-9a-fA-F]{64}$' "$root/packaging/update-key.txt"; then
  echo "skipped: the update's steps need a release key in packaging/update-key.txt"
  exit 0
fi
[ -x "$RELEASE_TOOL" ] || { ui_fail "no release tool at $RELEASE_TOOL (UI_RELEASE_TOOL)"; exit 1; }

ui_start_display
# The left screen has the display's output, so it is Qt's primary screen,
# where the design's window opens.
xrandr --setmonitor mitcad-left 1600/423x1000/265+0+0 screen > /dev/null &&
  xrandr --setmonitor mitcad-right 1600/423x1000/265+1600+0 none > /dev/null ||
  { ui_fail "the display could not be split into two screens (xrandr --setmonitor)"; exit 1; }
echo "     $(xrandr --listmonitors | tr '\n' ' ')"

# The release: this build's version, for an app that takes itself for 0.0.0,
# signed with a key made for this run, on a local HTTPS server.
VERSION=$("$REAL_APP" --version | sed -n 's/^MitCad //p')
[ -n "$VERSION" ] || { ui_fail "the build's version is unknown"; exit 1; }
case "$(uname -m)" in
  aarch64) PLATFORM=linux-arm64 ;;
  *) PLATFORM=linux-x64 ;;
esac
mkdir -p "$work/www" "$work/apps"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 2 -subj /CN=localhost \
  -addext "subjectAltName=IP:127.0.0.1,DNS:localhost" -keyout "$work/key.pem" -out "$work/cert.pem" \
  > /dev/null 2>&1 || { ui_fail "openssl could not make a certificate"; exit 1; }
SEED=$(openssl rand -hex 32)
PUBLIC=$(MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" public-key) || { ui_fail "no public key"; exit 1; }
python3 "$here/update-test-server.py" "$work/www" "$work/cert.pem" "$work/key.pem" "$work/requests.log" \
  "$work/port" &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/port" ] && break
  sleep 0.1
done
[ -s "$work/port" ] || { ui_fail "the HTTPS server did not start"; exit 1; }
BASE=https://127.0.0.1:$(cat "$work/port")

# fake_appimage file version start-page: a stand-in for MitCad's AppImage,
# which sets APPIMAGE as the runtime does and runs the build.
fake_appimage() {
  cat > "$1" << APP
#!/bin/sh
# MitCad $2 as an AppImage, for tools/ui-update-keeps-panels-test.sh.
echo "Fake AppImage $2 started" >&2
APPIMAGE=\$(readlink -f "\$0")
MITCAD_START_PAGE=$3
export APPIMAGE MITCAD_START_PAGE
exec "$REAL_APP" "\$@"
APP
  chmod 755 "$1"
}
fake_appimage "$work/apps/Mitcad.AppImage" 0.0.0 0
fake_appimage "$work/www/Mitcad.AppImage" "$VERSION" 1
MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" manifest --version "$VERSION" --date 2026-12-25 \
  --notes "$BASE/notes.html" --asset "$PLATFORM" "$work/www/Mitcad.AppImage" "$BASE/Mitcad.AppImage" \
  --out "$work/www/update-manifest.json" > /dev/null ||
  { ui_fail "mitcad-release could not sign the manifest"; exit 1; }
export MITCAD_UPDATE_URL=$BASE/update-manifest.json MITCAD_UPDATE_RELEASES_URL=$BASE/releases.json
export MITCAD_UPDATE_TEST_KEY=$PUBLIC MITCAD_UPDATE_TEST_CA=$work/cert.pem MITCAD_TEST_VERSION=0.0.0
unset MITCAD_NO_UPDATE_CHECK
# gdb cannot run the script that stands for the AppImage.
export UI_GDB=0
# The updated MitCad starts without arguments: Docked by the preference.
# Only the script asks for updates.
mkdir -p "$(dirname "$CONF")"
printf '[appearance]\nlayout=docked\n\n[updates]\nautomatic=false\n' > "$CONF"

# Each panel and the place it is floated at.
PANELS=("browserDock 1700,60 300x500" "commandDock 2100,60 320x500" "timelineDock 1700,700 600x160"
  "chatDock 2500,60 300x500")

# expect_places what description: the last "Dock state <what>: " line since
# the mark has every panel floating at its place, and none docked again.
expect_places() {
  local line panel
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Dock state $1: " | tail -1)
  [ -n "$line" ] || { ui_fail "$2: no 'Dock state $1: ' line"; exit 1; }
  for panel in "${PANELS[@]}"; do
    grep -qF -- "${panel%% *} floating ${panel#* }" <<< "$line" ||
      { echo "     $line"; ui_fail "$2: not '${panel%% *} floating ${panel#* }'"; exit 1; }
  done
  grep -qF ' docked: ' <<< "$line" && { echo "     $line"; ui_fail "$2: a panel docked again"; exit 1; }
  echo "ok   $2"
}

# wait_gone pid description: the process ends (ended and not yet reaped
# counts: the updated MitCad is no child of this script).
wait_gone() {
  for _ in $(seq 1 300); do
    grep -qs '^State:[[:space:]]*[^Z]' "/proc/$1/status" || return 0
    sleep 0.2
  done
  ui_fail "$2"
  exit 1
}

echo "--- 1. The update, with the panels on the right screen"
UI_MARK=0
export MITCAD_TEST_INPUT=$here/ui-scripts/update-keeps-panels.mitcad-ui
UI_APP=$work/apps/Mitcad.AppImage ui_start_app --ui=qt --no-mcp
OLD=$UI_RUNNER
wait_gone "$OLD" "MitCad did not close to install the update"
grep -q '^TestDriver: FAIL' "$UI_LOG" && { ui_fail "a failed driver step"; exit 1; }
wait "$OLD" || { ui_fail "the update driver failed"; exit 1; }
UI_RUNNER=""
unset MITCAD_TEST_INPUT
ui_expect_log "Update staged: 0.0.0 -> $VERSION" "the update installs as MitCad quits"
expect_places saved "the arrangement of the window worked in saved, not the last closed one's"
ui_expect_log "Fake AppImage $VERSION started" "the new AppImage started"
# Only the new MitCad's lines from here on: it writes on in the same log,
# where the old one's second design window has a "Dock state restored" too.
UI_MARK=$(grep -nxF "Fake AppImage $VERSION started" "$UI_LOG" | tail -1 | cut -d: -f1)
[ -n "$UI_MARK" ] || { ui_fail "the new AppImage's first line was not found"; exit 1; }
ui_expect_new "Update installed: 0.0.0 -> $VERSION" "the new version reports the update" 30
ui_expect_new "Dock state restored: " "the new version restores the panels" 30
expect_places restored "after the update every panel floats at its place"

echo "--- 2. Quit from the Start page, which hides the panels"
ui_expect_new "Start page shown" "the new version shows its Start page" 30
UI_WINDOW=""
for _ in $(seq 1 100); do
  UI_WINDOW=$(xdotool search --onlyvisible --name "$UI_TITLE_PATTERN" 2> /dev/null | head -1)
  [ -n "$UI_WINDOW" ] && break
  sleep 0.2
done
[ -n "$UI_WINDOW" ] || { ui_fail "the new MitCad shows no window"; exit 1; }
# The new process is the AppImage's own, no child of this script.
UI_RUNNER=$(xdotool getwindowpid "$UI_WINDOW")
[ -n "$UI_RUNNER" ] && [ "$UI_RUNNER" != "$OLD" ] || { ui_fail "no new process"; exit 1; }
ui_focus_main
ui_mark
# Not through ui_step, which takes the ended MitCad for a crashed one.
ui_key ctrl+q
wait_gone "$UI_RUNNER" "the new MitCad did not quit"
UI_RUNNER=""
expect_places saved "the hidden panels saved at the places they were shown at"

echo "--- 3. Started again"
UI_MARK=0
export MITCAD_TEST_INPUT=$here/ui-scripts/update-keeps-panels-restart.mitcad-ui MITCAD_START_PAGE=1
UI_APP=$REAL_APP ui_start_app --ui=qt --no-mcp
wait_gone "$UI_RUNNER" "the restart driver timed out"
wait "$UI_RUNNER" || { ui_fail "the restart driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the panels float at their places once the page is left"
expect_places restored "after a restart every panel floats at its place"

ui_finish 'UI the floating panels over an update'
