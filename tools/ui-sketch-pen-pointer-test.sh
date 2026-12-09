#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/view/PointerPreference.cpp app/view/PointerPreference.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/Sketch3dController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-pen-pointer.mitcad-ui tools/ui-scripts/sketch-pen-pointer-restart.mitcad-ui
# check-all sources: tools/ui-scripts/construction-cursor.json
# Preferences › Display › Sketch pen pointer (mitcad#3911): on by default
# (the sketch editor's idle pen, mitcad#3609); off, a 2D and a 3D sketch
# being edited show the idle arrow, the system's or with High-contrast
# pointer the high-contrast one, at once; the sketch tools' precision
# cross as before; on again, the pen at once. The choice is kept across a
# restart and applies to the design opened anew; Restore Defaults turns it
# on again.
# Through the real UI, two starts with the same settings, on
# tools/ui-scripts/construction-cursor.json (Sketch1 and 3DSketch1): the
# input scripts tools/ui-scripts/sketch-pen-pointer.mitcad-ui and
# sketch-pen-pointer-restart.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-pen-pointer-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-pen-pointer.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The standard pointer size: the pictures at their standard sizes.
export XCURSOR_SIZE=24
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
"$cli" run "$here/ui-scripts/construction-cursor.json" --save "$work/pen.mitcad" || exit 1
ui_start_display

# run <script>: one start of the app on the design with the input script,
# to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/pen.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch pen pointer driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|cursor" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start: the preference turned off and on in both sketch editors"
run sketch-pen-pointer
ui_expect_log 'Preferences: sketch pen pointer off' 'the preference saved off'
ui_expect_log 'Preferences: sketch pen pointer on' 'the preference saved on again'
ui_expect_log 'Sketch cursor: arrow' 'the arrow in a sketch being edited with the preference off'
ui_expect_log '3D view cursor: high-contrast arrow, hot spot 2,2' 'the high-contrast arrow with both preferences'
ui_expect_log 'Sketch cursor: pen, hot spot 2,21' 'the pen again when the preference is turned on'
ui_expect_log 'TestDriver: done' 'Sketch1 and 3DSketch1, off, high contrast, on, off'

echo "=== Second start: the choice kept, Restore Defaults"
run sketch-pen-pointer-restart
ui_expect_log 'Preferences: restore defaults, current group: display' 'Restore Defaults of the Display page'
ui_expect_log 'Sketch cursor: pen, hot spot 2,21' 'the pen again after Restore Defaults'
ui_expect_log 'TestDriver: done' 'kept across the restart, the default restored'
ui_finish 'UI sketch pen pointer'
