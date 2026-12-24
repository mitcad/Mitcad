#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverWindowFit.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-construction-colors-look.json
# check-all sources: tools/ui-scripts/plane-construction-colors-look-views.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-choose.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-fit.mitcad-ui
# Pictures of both cases reported for Plane color and Construction curve
# color (mitcad#4680, mitcad#4770) on Linux, for a person to look at, and
# the Preferences dialog's Display and Sketch pages with the new rows
# within 1366 x 690, on a test screen of the smallest supported size,
# 1366 x 768. The scripts of tools/ui-macos-plane-construction-colors-look-test.sh
# (which tells the cases and the pictures' names), on the design mitcad-cli
# makes (tools/ui-scripts/plane-construction-colors-look.json: the
# component Part active with Plane1, an Offset Plane; Sketch2 with a
# circle, two construction lines from its centre and a projected line),
# one run of MitCad, Floating, a fresh profile:
#   1. the default colours, light and dark background (the reporter's
#      case: Create Sketch's plane pick, the hover cue over Plane1 and over
#      XY; the commenter's: Sketch2 edited, Hide planes while sketching on
#      and off);
#   2. Plane color #2b323c and Construction curve color #20a0a0 chosen
#      through the color dialogs, each page pictured before and after;
#   3. the same pictures in the chosen colours;
#   4. both pages within 1366 x 690, last, so that a page too large fails
#      with every picture saved.
# The pictures are kept in MITCAD_UI_LOG_DIR when check-all gives one,
# else in build/: ui-plane-construction-colors-look-pictures/. The pages'
# sizes ("TestDriver: dialog fits: frame ..." and the pictures' frames) and
# the hover cues are printed at the end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plane-construction-colors-look-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The smallest supported screen (mitcad#25, mitcad#3890).
UI_SCREEN_WIDTH=1366
UI_SCREEN_HEIGHT=768
# One folder of its own under build/ for the design and the script, and
# one for the pictures, both written again by each run.
work=$root/build/ui-plane-construction-colors-look
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-plane-construction-colors-look-pictures
mkdir -p "$work" "$pictures"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$pictures MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
design=$work/plane-construction-colors-look.mitcad
"$cli" run "$here/ui-scripts/plane-construction-colors-look.json" --save "$design" || exit 1

# The script: the view passes once for each colour and background.
views=$here/ui-scripts/plane-construction-colors-look-views.mitcad-ui
passes() {
  local look
  for look in "$1-light" "$1-dark"; do
    printf 'set-env MITCAD_TEST_LOOK %s\nset-env MITCAD_TEST_LOOK_BACKGROUND %s\n' "$look" "${look##*-}"
    cat "$views"
  done
}
script=$work/plane-construction-colors-look.mitcad-ui
{
  echo 'wait-idle'
  echo "expect-ever '^View plane color: default, [1-9][0-9]* planes in #[0-9a-f]{6}\$'"
  # The component active, as reported (the design stores it so; again here
  # in case the open did not).
  echo "model-command '{\"cmd\":\"activate_component\",\"component\":\"Part\"}'"
  echo 'wait-idle'
  passes default
  cat "$here/ui-scripts/plane-construction-colors-look-choose.mitcad-ui"
  passes chosen
  cat "$here/ui-scripts/plane-construction-colors-look-fit.mitcad-ui"
} > "$script" || exit 1
export MITCAD_TEST_INPUT=$script

ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$design"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'plane and construction colors look driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
for colors in default chosen; do
  for background in light dark; do
    for case in reporter reporter-hover-offset-plane reporter-hover-xy \
      commenter-hide-planes-on commenter-hide-planes-off; do
      [ -s "$pictures/$colors-$background-$case.png" ] || ui_fail "no picture $colors-$background-$case.png"
    done
  done
done
for picture in settings-display-default settings-display-chosen settings-sketch-default settings-sketch-chosen; do
  [ -s "$pictures/$picture.png" ] || ui_fail "no picture $picture.png"
done
ui_expect_log 'Preferences: plane color #2b323c' 'Plane color saved'
ui_expect_log 'Preferences: construction curve color #20a0a0' 'Construction curve color saved'
ui_expect_log 'TestDriver: done' 'both cases pictured in both colours on both backgrounds, both pages within 1366 x 690'
grep -q '^TestDriver: FAIL line ' "$UI_LOG" && ui_fail 'a step of the driver failed'
echo '--- the Preferences dialog as pictured and fitted (frame sizes in pixels)'
grep -E 'TestDriver: (dialog fits|screenshot-dialog of)' "$UI_LOG" | sed 's/^/     /'
echo '--- the plane pick hover cues'
grep -E '^View plane hover cue: ' "$UI_LOG" | sort | uniq -c | sed 's/^/     /'
echo "pictures in $pictures"
ui_finish 'UI plane and construction curve colors look'
