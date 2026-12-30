#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: core/model/src/drawing/def.rs core/model-api/src/drawings.rs core/model-api/src/drawing.rs
# check-all sources: tools/ui-scripts/drawing-isometric-hidden-edges.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-isometric-hidden-edges.json
# Hidden Edges in an isometric view (mitcad#4116) through the real UI, the
# input script tools/ui-scripts/drawing-isometric-hidden-edges.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-isometric-hidden-edges.json: a block, its
# isometric view, its front view and a section of it), run in the Floating
# layout (Docked in this test's twin): the isometric view's Hidden Edges
# is enabled and off, a click turns it on and the sheet draws the hidden
# pen; the section view's is off and disabled with its tooltip.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-isometric-hidden-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-isometric-hidden-edges.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-isometric-hidden-edges.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-isometric-hidden-edges.json" --save "$work/block.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   a block with its isometric view, its front view and a section of it"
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
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "isometric hidden edges driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log '"hidden_lines":true' "the isometric view's Hidden Edges turned on ($layout)"
  ui_expect_log 'TestDriver: done' \
    "Hidden Edges enabled for the isometric view and drawn, disabled for the section view ($layout)"
  UI_RUNNER=""
}

if ui_layout_part docked; then
  run Docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run Floating --chrome=floating
fi
ui_finish 'UI drawing isometric hidden edges'
