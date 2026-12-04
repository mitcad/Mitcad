#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ConstrainedCurveLook.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/constrained-curve-look.mitcad-ui tools/ui-scripts/sketch-halo-face.json tools/cli
# The fully constrained curves' custom style on macOS (mitcad#3201, GitHub
# mitcad/Mitcad#746): the shared input script of
# tools/ui-constrained-curve-look-test.sh at the screen's own device pixel
# ratio (2 on a Retina display), through the real UI, Preferences being the
# Settings window. The custom width is checked against the ratio from the
# log, and the script's view-line-width steps read the view's pixels back:
# the custom circle wider than the free line. The view's frame after each
# measurement is kept in <output>/files/line-<step>.png.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-constrained-curve-look-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-halo-face.json" --save "$MITCAD_TEST_WORK/halo-face.mitcad" || exit 1
# The shared script, the view's frame saved after each measured line. The
# color dialog's HTML field is focused by its name: macOS has no Alt
# mnemonics, so the label's Alt+H reaches no field there.
script=$UI_OUT/constrained-curve-look.mitcad-ui
awk '/^key alt\+h$/ { print "focus-widget qt_colorname_lineedit"; next }
  { print }
  /^view-line-width / { printf "capture-view-image '\''${MITCAD_TEST_WORK}/line-%s.png'\''\n", $2 }' \
  "$here/ui-scripts/constrained-curve-look.mitcad-ui" > "$script" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it.
# --no-native-dialogs: the Qt color dialog with its HTML field.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100 \
  ui_run_app constrained-curve-look --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/halo-face.mitcad"
ui_expect_log '^Preferences: fully constrained curves custom, color #d02090, line width thick$' 'the custom style saved'
for step in free constrained; do
  [ -s "$MITCAD_TEST_WORK/line-$step.png" ] || ui_fail "no picture of the view at the $step line"
done
# "Sketch constrained curves: custom, ...; <n> curves <px> px (4 x ratio
# <r>) in #d02090, 0 outlined, ...": the custom width times the ratio.
# The Settings window applies each change at once (mitcad#3399), so the
# custom style is drawn and logged on its way (the color, then the width)
# before the one chosen: the lines drawn in the chosen style are checked,
# and there must be some.
chosen='^Sketch constrained curves: custom, color #d02090, line width thick; '
grep -Eq "$chosen" "$UI_LOG_FILE" || ui_fail 'no custom lines drawn in the chosen style'
bad=$(grep -E "$chosen" "$UI_LOG_FILE" |
  sed -n 's/.*; [0-9]* curves \([0-9.]*\) px (\([0-9.]*\) x ratio \([0-9.]*\)) in \(#[0-9a-f]*\), \([0-9]*\) outlined, .*/\1 \2 \3 \4 \5/p' |
  awk '{ if (($1 - $2 * $3) ^ 2 > 1e-6 || $2 != 4 || $4 != "#d02090" || $5 != 0) print }')
[ -z "$bad" ] || ui_fail "custom lines not drawn as chosen: $bad"
grep -qE '^Sketch constrained curves: custom, ' "$UI_LOG_FILE" || ui_fail 'no custom constrained curves line logged'
ui_expect_log '^TestDriver: done' 'the custom style drawn finished, edited and through the bodies, off and on again'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: fully constrained curves' custom style on macOS"
