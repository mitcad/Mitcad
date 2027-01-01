#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PlasticCommands.cpp app/commands/SnapFitInputs.cpp app/commands/SnapFitFigure.cpp
# check-all sources: core/model/src/features/plastic.rs core/model/src/features/plastic/foot.rs tools/cli
# check-all sources: tools/ui-scripts/snap-fit.mitcad-ui tools/ui-scripts/snap-fit.json
# Plastic Feature's Snap Fit (mitcad#6982, GitHub mitcad/Mitcad#1963) through
# the real UI, the shared input script tools/ui-scripts/snap-fit.mitcad-ui
# in the Floating and the Docked layout, on the design mitcad-cli makes of
# tools/ui-scripts/snap-fit.json: the figure of the sizes in light and dark; a
# catch square to a wall at 30 degrees without a pick, then Flip and Other
# Side, edited again each time; the point dragged by its handle, put below a
# construction point and typed; three points added as three snap fits in one
# undo step, with their windows in a mating body wider by the plastic rule's
# clearance; snap fits of a placed component edited with their points kept
# (mitcad#8162). The pictures are kept in MITCAD_UI_LOG_DIR when the check gives
# one, else in build/ (overwritten by the next run). Qt's GTK platform theme
# gives the palettes, as in ui-weld-figure-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-snap-fit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-snap-fit-pictures
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/snap-fit.mitcad-ui
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Snap Fit, $layout"
  work=$pictures/$layout
  mkdir -p "$work"
  # Without the design locks of a run stopped while its design was open (mitcad#6030).
  ui_clear_design_locks "$work"
  file=$work/snap-fit.mitcad
  "$cli" run "$here/ui-scripts/snap-fit.json" --save "$file" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design ($layout)"; exit 1; }
  export MITCAD_TEST_WORK=$work
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$file"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the snap fit driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Snap Fit catch toward face F1:side2' "$layout: square to the wall beside the click"
  ui_expect_log 'Snap Fit point 1 dragged to ' "$layout: the handle moves the point"
  ui_expect_log 'Added plastic feature (Snap Fit)' "$layout: snap fits added"
  ui_expect_log 'TestDriver: quit' "$layout: the placements, the points and the windows"
  cmp -s "$work/snap-fit-light.png" "$work/snap-fit-dark.png" &&
    ui_fail "$layout: the figure's dark picture is the same as the light one"
done
echo "ok   the pictures in $pictures"
ui_finish 'UI Snap Fit'
