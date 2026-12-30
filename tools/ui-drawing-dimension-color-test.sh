#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawings.rs core/model-api/src/drawing_templates.rs
# check-all sources: core/model/src/drawing/def.rs core/model/src/drawing/template_def.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-dimension-color.mitcad-ui tools/ui-scripts/drawing-dimension-color.json
# New Dimension Color (mitcad#6704, GitHub mitcad/Mitcad#1928) through the
# real UI, the input script tools/ui-scripts/drawing-dimension-color.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/drawing-dimension-color.json:
# a block's front view on an ISO A3 sheet), run twice: in the Docked layout
# and in the Floating one. Blue set in Drawing settings colors the next
# dimension, its own Color changes it, a leader note stays Auto, Save as
# Template… keeps the setting (the file is read here), and a drawing made
# with that template starts with it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-dimension-color-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-dimension-color.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-dimension-color.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-dimension-color.json" --save "$work/block.mitcad" || exit 1
ui_start_display

# run_layout NAME [app arguments]: the script in one layout, on a copy of the
# design and with a user's library of its own.
run_layout() {
  local layout=$1
  shift
  echo "=== New Dimension Color, $layout"
  local files=$work/$layout
  mkdir -p "$files/library"
  cp "$work/block.mitcad" "$files/block.mitcad"
  export MITCAD_TEST_WORK=$files
  export MITCAD_PRINT_LIBRARY_DIR=$files/library
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/block.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the dimension color driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  grep -Eq '"dimension_color": *"blue"' "$files/library/drawing-templates/blue-dimensions.json" ||
    { ui_fail "$layout: the saved template has no New Dimension Color"; exit 1; }
  ui_expect_log 'Drawing settings New Dimension Color: blue' "$layout: Blue set in Drawing settings"
  ui_expect_log 'Drawing annotation colors: 1 #0000ff' "$layout: a new dimension is drawn blue"
  ui_expect_log 'TestDriver: done' "$layout: the template carries the color to a new drawing"
}

if ui_layout_part docked; then
  run_layout docked --chrome=docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing dimension color'
