#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchController.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-keep-view.mitcad-ui tools/ui-scripts/sketch-keep-view.json
# Preferences › Sketch › Look at the sketch plane when a sketch opens
# (mitcad#5163, GitHub mitcad/Mitcad#1687) through the real UI, on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-keep-view.json: a box and a
# sketch on XY), in the Floating layout from a fresh profile
# (tools/ui-scripts/sketch-keep-view.mitcad-ui): on, Edit Sketch turns as
# before; off, Create Sketch on the box's top face and Edit Sketch keep the
# camera, a line drawn lands on the face, the palette's Look At still turns,
# Finish Sketch and Cancel Sketch put back the entry view, Perspective with
# Orthographic Faces turns orthographic in the sketch only; a plane seen
# edge-on still turns; Restore Defaults turns it on again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-keep-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-keep-view.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-keep-view.json" --save "$work/keep.mitcad" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-keep-view.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/keep.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch keep view driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""

ui_expect_log 'Sketch plane seen from TOP' 'on: Edit Sketch turned to the sketch'
ui_expect_log 'Preferences: look at the sketch plane when a sketch opens off' 'the preference turned off in Preferences › Sketch'
ui_expect_log 'Sketch view kept: the preference is off' 'off: Create Sketch and Edit Sketch kept the camera'
ui_expect_log 'Sketch view turned: plane seen edge-on' 'off: a plane seen edge-on still turned'
ui_expect_log 'Preferences: restore defaults, current group: sketch' 'Restore Defaults of the Sketch page'
ui_expect_log 'TestDriver: done' 'kept views, the line on the face, Look At, the entry view put back, the edge-on turn'
ui_finish 'UI sketch keep view'
