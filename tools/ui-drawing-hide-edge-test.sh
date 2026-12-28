#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_lines.rs core/model-api/src/drawing_hidden_edges.rs
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-api/src/drawing_annotations core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-hide-edge.mitcad-ui tools/ui-scripts/drawing-hide-edge.json
# Hide Edge in a drawing view's menu and Show Edge… in its panel
# (mitcad#6952) through the real UI, the shared input script
# tools/ui-scripts/drawing-hide-edge.mitcad-ui (also run by
# tools/ui-windows-drawing-hide-edge-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-hide-edge.json: a block with a pocket
# leaving through a round, its top view twice): the pocket's closed edge
# hidden in one view, still drawn in the other; two edges hidden at once;
# one brought back by its name and both by Show All, one undo step each.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-hide-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own settings folder, which ui_cleanup takes away.
work=$UI_CONFIG/drawing-hide-edge
mkdir -p "$work"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-hide-edge.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-hide-edge.json" --save "$work/pocket.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pocket.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hide edge driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing edge under the pointer: ' 'the menu found the edge under the pointer'
ui_expect_log 'TestDriver: done' 'edges hidden in a view and shown again'
ui_finish 'UI drawing hide edges in views'
