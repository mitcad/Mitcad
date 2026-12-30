#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-tangent-sides.mitcad-ui tools/ui-scripts/drawing-tangent-sides.json
# Tangent Near and Tangent Far chosen apart for two circles of the drawing's
# Dimension (mitcad#7829, GitHub mitcad/Mitcad#2085) through the real UI,
# the input script tools/ui-scripts/drawing-tangent-sides.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-tangent-sides.json):
# from top to top of two holes in either order by the right-click menu, the
# contact points and the value shown before the placing click; concentric
# circles, with Horizontal and Vertical in the direction menu; a held
# press's rim point; Cancel; the panel's Direction and Re-attach.
# In both layouts: the Direction is a control of the layout's own panel, and
# the menus open over the sheet each layout leaves free.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-tangent-sides-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-tangent-sides.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-tangent-sides.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-tangent-sides.json" --save "$work/made.mitcad" || exit 1
ui_start_display

# sides NAME [app arguments]: the script's steps in one layout, on a copy
# of the design in a folder of its own.
sides() {
  local name=$1
  shift
  echo "=== Near and far sides of two circles, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  cp "$work/made.mitcad" "$files/plate.mitcad" || { ui_fail "$name: no copy of the design"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/plate.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the tangent sides driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing contact points at 225.0,143.0 and 225.0,170.0' "$name: both tops marked before the placing click"
  ui_expect_log 'Drawing tool menu chose horizontal' "$name: Horizontal between concentric circles"
  ui_expect_log 'Drawing Re-attach done: annotation 1 linear on view 1 = 33' "$name: Re-attach with a side of each"
  ui_expect_log 'TestDriver: done' "$name: near and far sides of two circles"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  sides Floating --chrome=floating
fi
if ui_layout_part docked; then
  sides Docked --chrome=docked
fi
ui_finish 'UI drawing tangent sides'
