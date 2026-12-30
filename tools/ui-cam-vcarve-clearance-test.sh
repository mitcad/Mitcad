#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamToolFit.cpp app/cam/CamToolFit.hpp app/cam/MainWindowCam.cpp
# check-all sources: app/cam/CamOperationSections.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/cam/src/ops core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs
# check-all sources: core/model-cam/src/document/cam tools/cli
# check-all sources: tools/ui-scripts/cam-vcarve-clearance.mitcad-ui tools/ui-scripts/cam-vcarve-clearance.json
# V-Carve Clearance in the CNC panel (mitcad#5844; app/COMMANDS.md "V-Carve
# Clearance in the CNC panel"), the input script
# tools/ui-scripts/cam-vcarve-clearance.mitcad-ui on a router with a 6 mm
# and a 2 mm flat end mill, a pointed engraving cutter and a bull nose end
# mill (tools/ui-scripts/cam-vcarve-clearance.json), in the Floating and the
# Docked layout: a V-Carve added from its panel with two Clearance Tools
# (the offered end mill ticked by its button, the other by its row) makes
# three operations in one undo step, largest end mill first; one
# clearance's Allowance edited in its own panel; Generate leaves all three
# up to date; unticking a tool deletes its clearance and keeps the other.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-vcarve-clearance-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-vcarve-clearance.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-vcarve-clearance.mitcad-ui
# A window high enough for the V-Carve panel's rows.
UI_SCREEN_HEIGHT=1100
ui_start_display

# clearance NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
clearance() {
  local name=$1
  shift
  echo "=== V-Carve Clearance, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$cli" run "$here/ui-scripts/cam-vcarve-clearance.json" --save "$files/vcarve.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/vcarve.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the V-Carve Clearance driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'CAM V-Carve clearance tool offered and ticked: 1: 6 mm flat end mill' \
    "$name: the offered end mill ticked by its button"
  ui_expect_log 'CAM V-Carve clearances of V-Carve 1: added 1: 6 mm flat end mill, 3: 2 mm flat end mill' \
    "$name: two clearances added with the V-Carve, the larger first"
  ui_expect_log 'CAM operation edited: V-Carve Clearance 1 in Setup 1' "$name: a clearance's Allowance edited"
  ui_expect_log 'CAM V-Carve clearances of V-Carve 1: added none; kept V-Carve Clearance 1; deleted V-Carve Clearance 2' \
    "$name: an unticked tool's clearance deleted, the other kept"
  ui_expect_log 'TestDriver: done' "$name: three operations generated up to date, largest end mill first"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  clearance "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  clearance "Docked" --chrome=docked
fi
ui_finish 'UI V-Carve Clearance: the V-Carve panel adds, keeps and deletes its clearance tools'
