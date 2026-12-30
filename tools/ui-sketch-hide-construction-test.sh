#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFinishedConstruction.cpp app/sketch/FinishedConstruction.cpp
# check-all sources: app/sketch/FinishedConstruction.hpp app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/framework/ModelShapes.cpp
# check-all sources: app/MainWindowBrowserHover.cpp
# check-all sources: tools/ui-scripts/sketch-hide-construction.mitcad-ui tools/ui-scripts/sketch-hide-construction.json
# Preferences › Sketch › Hide construction geometry of finished sketches
# (mitcad#5841, GitHub mitcad/Mitcad#1835) through the real UI, on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-hide-construction.json: a
# sketch with a construction line and a rectangle). Turned on, the finished
# sketch shows only the rectangle; Edit Sketch shows the construction line
# again and Finish Sketch hides it; Revolve's Axis still picks it in the
# view; turned off, it is drawn again. The hover of the sketch's Browser
# row leaves the line out with the preference off and on, and draws it
# while Revolve's Axis takes sketch curves (mitcad#6768).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hide-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-hide-construction.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hide-construction.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hide-construction.json" --save "$work/construction.mitcad" || exit 1
ui_start_display

ui_start_app --ui=qt --no-mcp --open "$work/construction.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch hide construction driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preferences: hide construction geometry of finished sketches on' 'the preference turned on'
ui_expect_log 'Construction curves hidden: F1 (1)' 'the finished sketch leaves its construction line out'
ui_expect_log 'Revolve Axis: 1 sketch curve' "Revolve's Axis picks the hidden construction line"
ui_expect_log 'Preferences: hide construction geometry of finished sketches off' 'the preference turned off'
ui_expect_log 'TestDriver: done' 'hidden when finished, shown while edited and while an input takes sketch curves'
ui_finish 'UI sketch hide construction'
