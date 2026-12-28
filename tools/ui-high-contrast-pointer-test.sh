#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/view/PointerPreference.cpp app/view/PointerPreference.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/high-contrast-pointer.mitcad-ui tools/ui-scripts/sketch-halo-face.json
# Preferences › Appearance › High-contrast pointer (mitcad#3368): on, the 3D
# view's arrow the high-contrast arrow, also in a sketch and its Line tool
# with Sketch pen pointer and Sketch precision cross at their defaults
# (off, mitcad#4442); with both turned on the sketch editor's idle pen
# (mitcad#3609) its high-contrast form and the Line tool's precision cross
# its high-contrast form, the same hot spots, a click selecting the face
# under the pointer; off, the plain pen, the plain cross and, the sketch
# finished, the system's arrow again.
# Through the real UI, the input script
# tools/ui-scripts/high-contrast-pointer.mitcad-ui (also run by the macOS
# test) on tools/ui-scripts/sketch-halo-face.json. Runs at device pixel
# ratio 1 and again at 2 (UI_SCALE, QT_SCALE_FACTOR): the arrow's picture
# is 24 times the ratio device pixels wide and high.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-high-contrast-pointer-test.sh
set -uo pipefail
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-high-contrast-pointer.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The standard pointer size: the pictures at their standard sizes.
export XCURSOR_SIZE=24
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/high-contrast-pointer.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/sketch-halo-face.json" --save "$work/halo-face.mitcad" || exit 1
echo "=== Device pixel ratio $UI_SCALE"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/halo-face.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'high-contrast pointer driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
UI_RUNNER=""
device=$((24 * UI_SCALE))
ui_expect_log 'Preferences: high-contrast pointer on' 'the preference saved on'
ui_expect_log "3D view cursor: high-contrast arrow, hot spot 2,2, 24x24, ratio $UI_SCALE, ${device}x$device device pixels" \
  "the high-contrast arrow drawn at ratio $UI_SCALE, its tip the hot spot"
# Sketch pen pointer and Sketch precision cross off by default
# (mitcad#4442): the high-contrast arrow in the Line tool too.
ui_expect_log 'Sketch cursor: arrow, icon line, high contrast' 'the high-contrast arrow in the Line tool by default'
ui_expect_log 'Preferences: sketch precision cross on' 'the precision cross turned on'
ui_expect_log "Sketch cursor: bitmap 32x32, hot spot 10,10, ratio $UI_SCALE, icon line, high contrast" \
  'the high-contrast cross in the Line tool, the same hot spot'
# The idle sketch pen (mitcad#3609): its tip the hot spot at 2,21 of a
# 24 x 24 picture drawn at the ratio, with either contrast (whole lines:
# the plain one is the start of the high-contrast one).
pen="Sketch cursor: pen, hot spot 2,21, 24x24, ratio $UI_SCALE, ${device}x$device device pixels"
if grep -qxF -- "$pen, high contrast" "$UI_LOG"; then
  echo "ok   the high-contrast pen in the edited sketch, drawn at ratio $UI_SCALE"
else
  ui_fail "no '$pen, high contrast' in the log"
fi
ui_expect_log 'Preferences: high-contrast pointer off' 'the preference saved off'
if grep -qxF -- "$pen" "$UI_LOG"; then
  echo "ok   the plain pen with the preference off, drawn at ratio $UI_SCALE"
else
  ui_fail "no '$pen' in the log"
fi
ui_expect_log 'Sketch cursor: arrow' "the system's arrow again after Finish Sketch"
ui_expect_log "Sketch cursor: bitmap 32x32, hot spot 10,10, ratio $UI_SCALE, icon line" 'the plain cross again'
ui_expect_log 'TestDriver: done' 'on, a click, the pen, the Line tool, off'
ui_finish "UI high-contrast pointer at device pixel ratio $UI_SCALE"
