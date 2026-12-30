#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/LengthUnits.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-paper-units.mitcad-ui tools/ui-scripts/drawing-paper-units.json
# A drawing's Paper Units (mitcad#4580, GitHub #1598) through the real UI,
# the input script tools/ui-scripts/drawing-paper-units.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-paper-units.json: a
# design in inches, Drawing1 with a sheet in the design's units and one in
# mm, a custom grid of 12.7 mm): the sheet panel's Drawing settings show
# their paper lengths in inches on Sheet1 and in mm on Sheet2, take lengths
# typed in inches at their physical size, keep a rounded value only focused
# and left, and Paper Units Inches (in) chosen on one sheet shows both
# sheets in inches, undone, redone and reset, the stored lengths and the
# grid unchanged. Once in the Floating layout and once in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-paper-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-paper-units.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-paper-units.mitcad-ui
ui_start_display

# units NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
units() {
  local name=$1
  shift
  echo "=== Drawing paper units, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/drawing-paper-units.json" --save "$files/paper-units.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/paper-units.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the drawing paper units driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing paper lengths: Paper Units=The Sheet' "$name: the paper lengths were logged"
  ui_expect_log '"extension_gap":1.27' "$name: 0.05 in sent as 1.27 mm"
  ui_expect_log '"paper_units":"in"' "$name: Paper Units Inches (in) sent the drawing edit"
  ui_expect_log '"paper_units":null' "$name: The Sheet's sent the reset"
  ui_expect_log 'TestDriver: done' "$name: the lengths followed the units and kept their sizes"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  units "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  units "Docked" --chrome=docked
fi
ui_finish 'UI drawing paper units'
