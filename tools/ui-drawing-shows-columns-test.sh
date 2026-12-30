#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-shows-columns.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-shows-columns.json
# A base view's Shows list with its Hidden and Tangent columns at the
# drawing panel's narrowest (mitcad#5377, follow-up of mitcad#5158) through
# the real UI: the shared input script
# tools/ui-scripts/drawing-shows-columns.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-shows-columns.json: two blocks with slots
# hidden from the front, one in the root and one in a component, with names
# longer than the narrowest panel has room for), in the Floating layout (Docked
# in this test's twin). The panel widened for the names while the list is open,
# every name whole, the Hidden and Tangent boxes at the right of every row; one
# body's Hidden box draws its hidden lines alone, Use View Style takes the
# choice away; the keys reach and toggle every box of a row; folded, the panel
# at its chosen width again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-shows-columns-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-shows-columns.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-shows-columns.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-shows-columns.json" --save "$work/blocks.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   two blocks with long names and their front view"
ui_start_display

# run <layout name> [app arguments...]: the input script once in a layout.
run() {
  local layout=$1
  shift
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/blocks.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Shows columns driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log ' for the Shows names (chosen 230)' \
    "the panel widened for the Shows names at its narrowest ($layout)"
  ui_expect_log 'Drawing view 1 Shows current cell Mounting Plate Left: Tangent' \
    "the keys reached a row's Tangent box ($layout)"
  ui_expect_log 'TestDriver: done' \
    "names whole, boxes at the right, Hidden and Use View Style drawn, every box by the keys ($layout)"
  UI_RUNNER=""
}

if ui_layout_part docked; then
  run Docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run Floating --chrome=floating
fi
ui_finish 'UI drawing Shows columns'
