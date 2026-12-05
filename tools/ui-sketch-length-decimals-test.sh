#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/UnitsDialog.cpp app/browser/UnitsDialog.hpp app/browser/BrowserController.cpp
# check-all sources: app/sketch/SketchLengthText.hpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/EditTools.cpp app/browser/DocumentSnapshot.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/sketch_length_decimals.rs core/model-api/src/lib.rs
# check-all sources: tools/ui-scripts/sketch-length-decimals.mitcad-ui tools/ui-scripts/sketch-length-decimals.json
# Sketch length decimal places (mitcad#3401), through the real UI on a
# design that mitcad-cli makes (tools/ui-scripts/sketch-length-decimals.json:
# lengths of 12.3456, 12.3457 driven, 12 and 12.345678 mm, a radius that is
# an expression, a radius of 6.17283 and an angle, in a design without
# places of its own): four places by default in the drawn texts, the
# tooltip, the pointer's place and Edit Dimension (12.345678 shown rounded
# and kept when accepted unchanged, a typed value set as typed, the R/Ø
# switch rounded); the Units dialog's Sketch length decimal places for mm
# alone as one undo step, then inches and metres with their own places in
# one undo step, each unit's places shown again in the dialog and Cancel
# changing nothing; the sketch in inches with five places; Undo back to mm
# with six. The steps are tools/ui-scripts/sketch-length-decimals.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-length-decimals-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-length-decimals.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-length-decimals.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-length-decimals.json" --save "$work/decimals.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/decimals.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch length decimals driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch value editor: 12.3457 unchanged, sends 12.345678' 'the rounded value accepted unchanged keeps every digit'
ui_expect_log 'Units: sketch length decimal places 2 m, 5 in' 'inches and metres with their own places in one step'
ui_expect_log 'Undo: Change Units to in' 'the unit and its places taken back as one step'
ui_expect_log 'TestDriver: done' 'sketch length decimal places'
ui_finish 'UI sketch length decimal places'
