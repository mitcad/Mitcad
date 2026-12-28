#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features core/model-leaves/src/features core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-sizes-edges.mitcad-ui tools/ui-scripts/sheet-flange-sizes-edges.json
# A flange on several edges shows its Angle and Length in the view
# (mitcad#4727, MitCad Cloud report #1877) through the real UI, the input
# script tools/ui-scripts/sheet-flange-sizes-edges.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sheet-flange-sizes-edges.json),
# in the Floating and the Docked layout: the reported flange (Inside, -90
# degrees, Inner Length 22 on two edges that meet at a corner, a 3 mm sheet
# with a 1 mm bend radius) edited shows its Angle and Length with their
# values on its first edge, no offsets or relief, and the dimensions
# follow the panel's changed Length and Angle and a drag of the Length's
# knob.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flange-sizes-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-flange-sizes-edges.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-sizes-edges.mitcad-ui
ui_start_display

# edges NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
edges() {
  local name=$1
  shift
  echo "=== Flange's sizes on several edges, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sheet-flange-sizes-edges.json" --save "$files/flange-edges.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/flange-edges.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the flange sizes driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Editing F4 with Flange' "$name: the flange on two edges opened in Flange"
  ui_expect_log 'TestDriver: done' \
    "$name: Angle and Length shown on the first edge, following the panel's values and the knob"
}

edges "Floating" --chrome=floating
if ui_layout_part docked; then
  edges "Docked" --chrome=docked
fi
ui_finish 'UI sheet flange sizes on several edges'
