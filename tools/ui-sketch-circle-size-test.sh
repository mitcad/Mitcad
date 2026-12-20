#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchFieldStyle.cpp app/view/ViewController.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-circle-size.mitcad-ui tools/ui-scripts/sketch-circle-size-slot.json
# check-all sources: app/sketch/CircleDimensionChoice.cpp app/sketch/CircleDimensionChoice.hpp
# Circle and arc dimensions: radius or diameter (mitcad#3213, GitHub
# mitcad/Mitcad#792), through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-circle-size-slot.json: a circle whose radius is
# base + 2 mm, used by dep = d1 + 5 mm, and a half circle arc): Make
# Diameter from the dimension's context menu and Edit Dimension's R/Ø
# switch (Ctrl+D; Esc keeps it) make the radius 2 * (base + 2 mm) with dep
# kept at 15, one undo step each; the tool's right-click menu makes one
# driven diameter of the arc; the next placement starts from the
# preference and its value editor's switch makes it a diameter; under Auto
# a slot's end arc gets a driven diameter of the slot's width, 8
# (mitcad#5479); Preferences
# › Sketch › Circle and arc dimensions set to Radius makes a circle's
# radius. The steps are tools/ui-scripts/sketch-circle-size.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-circle-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-circle-size.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-circle-size.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-circle-size-slot.json" --save "$work/circles.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/circles.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'circle size driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Undo: Make Diameter in Sketch1' 'Make Diameter and the editor switch, one undo step each'
ui_expect_log 'Sketch value editor: diameter, now 2 * (base + 2 mm)' 'the R/Ø switch shows the wrapped expression'
ui_expect_log 'Sketch Dimension preview: diameter (20.00)' 'a driven diameter of an arc from the menu'
grep -Eq 'Added dimension k[0-9]+ diameter d[0-9]+ = 24 mm$' "$UI_LOG" ||
  { ui_fail 'no diameter added with the value 24 after the editor switch'; exit 1; }
echo 'ok   the next placement starts from the preference and its switch makes a diameter'
grep -Eq 'Added driven dimension k[0-9]+ diameter = 8[.]00$' "$UI_LOG" ||
  { ui_fail 'no diameter of the slot width on a slot end under Auto'; exit 1; }
echo 'ok   a slot end gets a diameter, the slot width, under Auto'
ui_expect_log 'Preferences: circle and arc dimensions radius' 'the preference set to Radius'
ui_expect_log 'TestDriver: done' 'radius and diameter switches'
ui_finish 'UI sketch circle and arc dimensions'
