#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src geometry/src/drawing_section_path.cpp
# check-all sources: tools/ui-scripts/drawing-section-drag.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-section-drag.json
# A placed section's line dragged with no tool active (mitcad#4103: the
# drag of a selected section's corner crashed the app, as its snap asked
# the pick for a tool when there was none) and an offset section of three
# legs made by its clicks (mitcad#3954), through the real UI: the input
# script tools/ui-scripts/drawing-section-drag.mitcad-ui on a plate with
# staggered holes that mitcad-cli makes
# (tools/ui-scripts/drawing-section-drag.json: its top view, a straight
# and an angled section), in the Docked and the Floating layout. A
# straight, an angled and an offset section's corner and an offset
# section's leg dragged near a hole's centre snap onto it and edit the
# section; with Shift held from the press on, the corner stays where it is
# dropped. A section's depth set in its panel and by its line dragged on the
# parent, and an angled section's leg turned square to an edge at 73 degrees
# (mitcad#6983).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-section-drag-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-section-drag.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-section-drag.mitcad-ui
ui_start_display

# drags NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
drags() {
  local name=$1
  shift
  echo "=== Section line drags, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/drawing-section-drag.json" --save "$files/plate.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli: the design"; }
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@" --open "$files/plate.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the section drag driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing line ended: 6 corners on view 1' "$name: an offset section's six corners clicked"
  ui_expect_log 'Drawing view 2 section line corner 0 dragged to 150.0,130.0' \
    "$name: a straight section's corner snapped with no tool"
  ui_expect_log 'Drawing view 3 section line corner 2 dragged to 210.0,170.0' \
    "$name: an angled section's corner snapped with no tool"
  ui_expect_log 'Drawing view 4 section line leg 2 dragged to 240.0,150.0' \
    "$name: an offset section's leg snapped with no tool"
  ui_expect_log 'Drawing view 2 depth line 0 dragged to ' "$name: a section's depth line dragged"
  ui_expect_log 'Drawing snap: section line at 343 degrees' "$name: a leg square to an inclined edge"
  ui_expect_log 'TestDriver: quit' "$name: the clicks and the drags ran"
}

if ui_layout_part docked; then
  drags "Docked" --chrome=docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  drags "Floating" --chrome=floating
fi
ui_finish 'UI drawing section drag'
