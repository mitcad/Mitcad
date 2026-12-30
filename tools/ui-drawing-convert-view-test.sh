#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_convert_view.rs core/model-api/src/drawings.rs
# check-all sources: core/model/src/drawing/convert_view_def.rs core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-convert-view.mitcad-ui tools/ui-scripts/drawing-convert-view.json
# Convert to Base View and Convert to Projected View… of a drawing's views
# (mitcad#6966) through the real UI, in the Docked and the Floating layout
# (the Drawings dock and card): the input script
# tools/ui-scripts/drawing-convert-view.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-convert-view.json): a projected
# view made a base view that outlives its old parent, a base view made a
# projected view of the view clicked, one refused, Esc, and both from the
# Drawings card's rows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-convert-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-convert-view.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-convert-view.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-convert-view.json" --save "$work/views.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design).
run_layout() {
  local layout=$1
  shift
  cp "$work/views.mitcad" "$work/views-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/views-$layout.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "convert view driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing Convert to Projected View ended: view 3' "$layout: a base view made a projected view of the one clicked"
  ui_expect_log 'Drawings card menu: Convert to Base View | Hide' "$layout: a projected view converted from its row"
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
ui_finish 'UI drawing convert view'
