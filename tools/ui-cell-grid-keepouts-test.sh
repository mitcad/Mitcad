#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CellGridCommands.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/cell_grid.rs core/model-leaves/src/features/cell_grid
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/cell-grid-keepouts.mitcad-ui tools/ui-scripts/cell-grid-keepouts.json
# Cell Grid's Keep-Out Profiles and Keep-Out Edge Cells (mitcad#4869, after
# mitcad#4775) through the real UI, in the Floating and the Docked layout:
# the input script tools/ui-scripts/cell-grid-keepouts.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/cell-grid-keepouts.json). A Cell
# Grid on a sketch's rectangle region (a circle nested in it) with another
# sketch's rectangle picked as a Keep-Out Profile and Keep-Out Edge Cells
# Trimmed: the preview's and the committed feature's cell counts agree,
# with the cells and the volume the script works out; edited again from
# the timeline, the panel shows both inputs as committed, and Whole at the
# keep-outs leaves the crossed cells out.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cell-grid-keepouts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-cell-grid-keepouts.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/cell-grid-keepouts.mitcad-ui
ui_start_display

# keepouts NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
keepouts() {
  local name=$1
  shift
  echo "=== Cell Grid keep-out profiles, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/cell-grid-keepouts.json" --save "$files/cell-grid-keepouts.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/cell-grid-keepouts.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Cell Grid driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Cell Grid Keep-Out Profiles: 1 profile' "$name: a keep-out profile picked"
  ui_expect_log 'Preview Cell Grid: ok, remark: 37 cells (26 whole, 11 trimmed), open area 1727.1' \
    "$name: trimmed at the keep-outs, previewed"
  ui_expect_log 'Feature remark: 37 cells (26 whole, 11 trimmed), open area 1727.1' \
    "$name: the same cells committed"
  ui_expect_log 'Feature remark: 26 cells, open area 1441.07 mm' "$name: edited to Whole at the keep-outs"
  ui_expect_log 'TestDriver: done' "$name: Keep-Out Profiles and Keep-Out Edge Cells kept through an edit"
}

keepouts "Floating" --chrome=floating
if ui_layout_part docked; then
  keepouts "Docked" --chrome=docked
fi
ui_finish 'UI Cell Grid keep-out profiles'
