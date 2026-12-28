#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/PlaneAndConstructionColors.cpp
# check-all sources: app/view/PlaneAndConstructionColors.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/Cursors.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/plane-construction-colors.json
# check-all sources: tools/ui-scripts/plane-construction-colors.mitcad-ui
# check-all sources: tools/ui-scripts/plane-construction-colors-restore.mitcad-ui
# Preferences › Display › Plane color and Preferences › Sketch ›
# Construction curve color (mitcad#4680, GitHub mitcad/Mitcad#1616) through
# the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/plane-construction-colors.json: a construction plane and
# a sketch with a circle and construction lines from its centre):
#   - the Floating layout on a fresh profile
#     (tools/ui-scripts/plane-construction-colors.mitcad-ui): the default
#     colours at the start; Plane color #505a64 and Construction curve
#     color #20a0a0 chosen, saved and drawn, outside and in sketch mode;
#   - the Docked layout, MitCad started again on the same settings
#     (tools/ui-scripts/plane-construction-colors-restore.mitcad-ui): both
#     colours drawn at the start of the reopened design; Restore Defaults of
#     Display and then of Sketch give the default colours back, the
#     construction lines' the same as the first run's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plane-construction-colors-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-plane-construction-colors${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/plane-construction-colors.json" --save "$work/plane-construction-colors.mitcad" || exit 1

# run_layout chrome script: the input script in that layout.
run_layout() {
  echo "--- the $1 layout: $2"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/plane-construction-colors.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "plane and construction colors driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
}

# The construction lines' colour the view logged first and last.
construction_colors() {
  grep -oE 'free construction [0-9.]+ px in #[0-9a-f]{6}, dashed$' "$UI_LOG" | grep -oE '#[0-9a-f]{6}'
}

ui_start_display
run_layout floating plane-construction-colors.mitcad-ui
ui_expect_log 'Preferences: plane color #505a64' 'floating: Plane color saved'
ui_expect_log 'Preferences: construction curve color #20a0a0' 'floating: Construction curve color saved'
ui_expect_log 'TestDriver: done' 'floating: the planes and the construction lines drawn in the chosen colours'
default_construction=$(construction_colors | head -1)
[ -n "$default_construction" ] && [ "$default_construction" != '#20a0a0' ] ||
  { ui_fail "no default construction colour logged (got '$default_construction')"; exit 1; }
echo "ok   floating: the construction lines in $default_construction by default"

if ui_layout_part docked; then
  run_layout docked plane-construction-colors-restore.mitcad-ui
  ui_expect_log 'TestDriver: done' 'docked: the choices kept after a restart, Restore Defaults gives the defaults back'
  restored=$(construction_colors | tail -1)
  [ "$restored" = "$default_construction" ] ||
    { ui_fail "construction lines in $restored after Restore Defaults, not $default_construction"; exit 1; }
  echo "ok   docked: the construction lines in $restored again after Restore Defaults"
fi
ui_finish 'UI plane and construction curve colors'
