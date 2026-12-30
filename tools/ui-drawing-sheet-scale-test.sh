#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drafting_viewports.rs core/model/src/drawing/def.rs
# check-all sources: core/model/src/drawing/view_frames_def.rs core/model/src/drawing/drafting_def.rs
# check-all sources: tools/ui-scripts/drawing-sheet-scale.mitcad-ui tools/ui-scripts/drawing-sheet-scale.json
# Views at the sheet's scale (mitcad#6965, GitHub mitcad/Mitcad#1975) through
# the real UI, the input script tools/ui-scripts/drawing-sheet-scale.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/drawing-sheet-scale.json:
# a drawing with one base view at 1:1 and a rectangle in its model space),
# run in the Floating layout (Docked in this test's twin). A second base view
# and a model space view start at The Sheet's (1:1); one set to 1:2 is
# labelled SCALE 1:2 until it is back at the sheet's; the first base view set
# to 1:2 takes both along.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-scale-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-scale.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-scale.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-scale.json" --save "$work/scale.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/scale.mitcad" "$work/scale-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/scale-$layout.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet scale driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Drawing option scale starts at the sheet's" "$layout: Base View started at the sheet's scale"
  ui_expect_log "Drawing view 2 scale: The Sheet's (1:1) (1.000)" "$layout: the second base view's panel says it"
  ui_expect_log 'Drawing view 2 scale: 1:2 (0.500)' "$layout: it took a scale of its own"
  ui_expect_log "Drawing model space view 3 panel: scale The Sheet's (1:1)" "$layout: the model space view's panel says it"
  ui_expect_log 'Drawing view 1 scale: 1:2 (0.500)' "$layout: the sheet's scale changed"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default there) in the Docked twin alone, Floating in
# the test's own run alone: neither uses anything of the other's (mitcad#7777).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing sheet scale'
