#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/RibbonLabels.cpp app/icons tools/cli
# check-all sources: app/resources/layout/default.json core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-drawing/src/annotate.rs
# check-all sources: core/model-drawing/src/edge_break.rs core/model/src/drawing/annotate_def.rs
# check-all sources: core/model-leaves/src/drawing/edge_break_def.rs
# check-all sources: tools/ui-scripts/drawing-edge-break.mitcad-ui tools/ui-scripts/drawing-edge-break.json
# Edge break symbols (ISO 13715, mitcad#3793) through the real UI, the
# input script tools/ui-scripts/drawing-edge-break.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-edge-break.json: a block
# seen in a top view), run in the Docked layout and again in the Floating
# one: Edge Break Symbol puts +1 on the block's corner, its panel makes it
# a range and then an undercut, and an undo brings the range back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-edge-break-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-edge-break.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-edge-break.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-edge-break.json" --save "$work/block.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display

# run <layout name> [app arguments...]: the input script once in a layout.
run() {
  local layout=$1
  shift
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/block.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "edge break symbol driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log '"type":"edge_break"' "the edge break symbol asked for ($layout)"
  ui_expect_log 'Drawing panel edge break symbol: passing, size 1, second size 0.2' \
    "its panel with the range ($layout)"
  ui_expect_log 'TestDriver: done' "+1 placed on the corner, made a range and an undercut, undone ($layout)"
  UI_RUNNER=""
}

if ui_layout_part docked; then
  run Docked
fi
run Floating --chrome=floating
ui_finish 'UI drawing edge break symbols'
