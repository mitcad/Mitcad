#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrintRegionsCommands.cpp core/model/src/features/print_regions.rs
# check-all sources: core/model/src/mesh_tools/print_regions.rs core/model/src/document/print_region_looks.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/print-regions-panel.mitcad-ui tools/ui-scripts/print-regions-panel.json
# The Print Regions panel (mitcad#4002, follow-up of mitcad#3837) through
# the real UI, the shared steps tools/ui-scripts/print-regions-panel.mitcad-ui
# (also run by tools/ui-windows-print-regions-panel-test.ps1) on the design
# mitcad-cli makes (tools/ui-scripts/print-regions-panel.json, run in the
# work folder, where it writes its STL file), in the Floating and then the
# Docked layout: Cancel writes nothing; a height band split into three
# closed pieces; three regions painted by an angle growth, a kept height
# band, lassos and brush clicks added and taken out, the third merged into
# the second, and OK's feature read back with the regions' colors and picks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-regions-panel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-print-regions-panel.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/print-regions-panel.mitcad-ui
ui_start_display

# run_layout floating|docked: the script's steps in that layout, on a new
# copy of the design in a folder of its own.
run_layout() {
  local layout=$1
  echo "--- $layout"
  local files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  (cd "$files" && "$cli" run "$here/ui-scripts/print-regions-panel.json" --save "$files/print-regions.mitcad") || exit 1
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$files/print-regions.mitcad"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the Print Regions driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: the Print Regions driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Command Print Regions cancelled' "$layout: Cancel closed the panel"
  ui_expect_log 'Added print regions of F2.b0: 1 regions, split' "$layout: a height band split into pieces"
  ui_expect_log 'Print Regions: merged into region 2' "$layout: the third region merged into the second"
  ui_expect_log 'Added print regions of F2.b0: 2 regions' "$layout: the regions' colors committed"
  ui_expect_log 'TestDriver: done' "$layout: each pick, the merge, the split and Cancel as the panel says"
}

run_layout floating
run_layout docked
ui_finish 'UI Print Regions panel'
