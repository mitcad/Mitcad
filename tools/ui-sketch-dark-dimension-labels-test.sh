#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DimensionLabelLook.cpp app/sketch/DimensionLabelLook.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/ShownDimensions.cpp app/view/ViewController.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-dark-dimension-labels.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-dark-dimension-labels.json
# Placed sketch dimensions' labels with Preferences › Sketch › Dark value
# fields on a dark view (mitcad#6956), through the real UI: the input script
# tools/ui-scripts/sketch-dark-dimension-labels.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-dark-dimension-labels.json).
# Off, the labels are light on a dark view; on, dark, in the open sketch and
# where the dimensions show outside sketch mode; light on a light view. The
# design stays in the work folder (build/ui-sketch-dark-dimension-labels,
# overwritten by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dark-dimension-labels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-sketch-dark-dimension-labels
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/labels.mitcad
"$cli" run "$here/ui-scripts/sketch-dark-dimension-labels.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the sketch with two dimensions"; exit 1; }
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-dark-dimension-labels.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'dark dimension labels driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the dimension labels dark on a dark view'
ui_finish 'UI sketch dark dimension labels'
