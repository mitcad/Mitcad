#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/PickList.cpp app/view/PickList.hpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverSketch.cpp tools/cli geometry/src/drawing.cpp
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-undrawn-pick.mitcad-ui tools/ui-scripts/drawing-undrawn-pick.json
# Hidden and tangent edges a drawing view leaves out (mitcad#3571, a
# follow-up of mitcad#3499) through the real UI, in the Docked and the
# Floating layout, the shared input script
# tools/ui-scripts/drawing-undrawn-pick.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-undrawn-pick.json: a plate with
# a rounded top edge and a pocket cut into its bottom whose closed end is
# rounded along one wall, in three top views: without hidden or tangent
# edges, with hidden edges only, with tangent edges only). The Dimension
# tool's plain click on an edge the view leaves out never takes it (on a
# rounding's tangent edge it takes the rounding's axis, which lies under
# the edge seen from above, where the view draws the rounding's outline;
# the pocket's rounding, which the plate hides, only with hidden edges
# on, mitcad#3615);
# a press held still there lists it in words ("Tangent edge of ...",
# "Tangent edge point of ...", "Hidden edge of ...", "Hidden point of
# ...", "Hidden round face of ..."); a tangent edge the plate hides is
# named a tangent edge with hidden edges on and a hidden edge with
# tangent edges on; where the view draws a hidden edge, the click takes
# it, and a drawn tangent edge over a rounding's axis is taken by the
# click and listed as a plain edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-undrawn-pick-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-undrawn-pick.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-undrawn-pick.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-undrawn-pick.json" --save "$work/plate.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
echo "ok   a plate with a rounded edge and a rounded pocket, with a drawing of three views made"
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/plate.mitcad" "$work/plate-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/plate-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "undrawn pick driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Tangent edge point of ' "$layout: the hidden tangent edge's end listed in words"
  ui_expect_log 'Hidden point of ' "$layout: the pocket's hidden corner listed in words"
  ui_expect_log 'Hidden round face of ' "$layout: the pocket's hidden rounding listed in words"
  ui_expect_log 'Drawing pick: nothing at ' "$layout: a plain click on an edge the view leaves out took nothing"
  ui_expect_log 'Drawing picks dropped: Dimension' "$layout: an edge the view draws taken by a plain click"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish 'UI drawing undrawn pick'
