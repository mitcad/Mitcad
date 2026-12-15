#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/SettingsWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/plane-construction-colors-look.json
# check-all sources: tools/ui-scripts/plane-construction-colors-look-views.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-choose.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-look-fit.mitcad-ui
# Pictures of both cases reported for Plane color and Construction curve
# color (mitcad#4680, mitcad#4770) on macOS, for a person to look at, and
# the Settings window's Display and Sketch panes with the new rows within
# 1366 x 690. On the design mitcad-cli makes
# (tools/ui-scripts/plane-construction-colors-look.json: the component Part
# active with Plane1, an Offset Plane; Sketch2 with a circle, two
# construction lines from its centre and a projected line), one run of
# MitCad, Floating, a fresh profile:
#   1. The default colours: the passes of
#      tools/ui-scripts/plane-construction-colors-look-views.mitcad-ui on
#      the light and then the dark background (the reporter's case: Create
#      Sketch's plane pick, the hover cue over Plane1 and over XY; the
#      commenter's: Sketch2 edited, Hide planes while sketching on and
#      off).
#   2. Plane color #2b323c and Construction curve color #20a0a0 chosen in
#      the Settings window (plane-construction-colors-look-choose.mitcad-ui),
#      each pane pictured before and after, its frame logged.
#   3. The same passes in the chosen colours, light and dark.
#   4. Both panes within 1366 x 690 (plane-construction-colors-look-fit.mitcad-ui),
#      last, so that a pane too large fails with every picture saved.
# The pictures land in <output>/files: <colours>-<background>-<case>.png
# (default-light-reporter.png, chosen-dark-reporter-hover-offset-plane.png,
# default-dark-commenter-hide-planes-off.png, ...) and
# settings-<pane>-<default|chosen>.png. The panes' sizes are the log's
# "TestDriver: dialog fits: frame ..." and "TestDriver: screenshot-dialog of
# SettingsWindow 'Settings', <w> x <h> ..." lines, printed at the end.
# Usage: tools/ui-macos-plane-construction-colors-look-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-plane-construction-colors-look-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=600
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/plane-construction-colors-look.mitcad
"$cli" run "$here/ui-scripts/plane-construction-colors-look.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run plane-construction-colors-look.json' >&2; exit 1; }

# The script: the view passes once for each colour and background. The
# color dialog's HTML field is focused by its name: macOS has no Alt
# mnemonics, so the label's Alt+H reaches no field there.
views=$here/ui-scripts/plane-construction-colors-look-views.mitcad-ui
passes() {
  local look
  for look in "$1-light" "$1-dark"; do
    printf 'set-env MITCAD_TEST_LOOK %s\nset-env MITCAD_TEST_LOOK_BACKGROUND %s\n' "$look" "${look##*-}"
    cat "$views"
  done
}
script=$UI_OUT/plane-construction-colors-look.mitcad-ui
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
} | awk '/^key alt\+h$/ { print "focus-widget qt_colorname_lineedit"; next } { print }' > "$script" || exit 1

# Preferences is the Settings window here (no OK): Cmd+W closes it.
# --no-native-dialogs: the Qt color dialog with its HTML field.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100 \
  ui_run_app plane-construction-colors-look --ui=qt --chrome=floating --no-native-dialogs --no-recovery --no-mcp \
  --open "$design"
for colors in default chosen; do
  for background in light dark; do
    for case in reporter reporter-hover-offset-plane reporter-hover-xy \
      commenter-hide-planes-on commenter-hide-planes-off; do
      picture=$MITCAD_TEST_WORK/$colors-$background-$case.png
      [ -s "$picture" ] || ui_fail "no picture $picture"
    done
  done
done
for picture in settings-display-default settings-display-chosen settings-sketch-default settings-sketch-chosen; do
  [ -s "$MITCAD_TEST_WORK/$picture.png" ] || ui_fail "no picture $MITCAD_TEST_WORK/$picture.png"
done
ui_expect_log '^Preferences: plane color #2b323c$' 'Plane color saved from the Settings window'
ui_expect_log '^Preferences: construction curve color #20a0a0$' 'Construction curve color saved from the Settings window'
ui_expect_log '^TestDriver: done' 'both cases pictured in both colours on both backgrounds, both panes within 1366 x 690'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
echo '--- the Settings window as pictured and fitted (frame sizes in points)'
grep -E 'TestDriver: (dialog fits|screenshot-dialog of)' "$UI_LOG_FILE" | sed 's/^/     /'
echo '--- the plane pick hover cues'
grep -E '^View plane hover cue: ' "$UI_LOG_FILE" | sort | uniq -c | sed 's/^/     /'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: plane and construction curve colors look on macOS; pictures in $MITCAD_TEST_WORK"
  exit 1
fi
echo "PASS: plane and construction curve colors look on macOS; pictures in $MITCAD_TEST_WORK"
