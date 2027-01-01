#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp core/sketch core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-end-point.mitcad-ui tools/ui-scripts/sketch-tangent-end-point.json
# Tangent on a curve's end point and a curve (mitcad#5277, GitHub
# mitcad/Mitcad#1714), through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-tangent-end-point.json): the pick pair
# adds the Coincident of the end on the curve and the Tangent of the end's
# own curve with it at that end, as one undo step that one Undo takes back,
# for a line's end and a circle, an arc's end and a circle, a line's end
# and an arc, and a line's end and an ellipse, in both pick orders and from
# a preselection (Shift+T and the Tangent command); an end Coincident holds
# on the circle already gets only the Tangent; a standalone point, a corner
# of two lines and an end with its own curve are refused, each with its
# reason; a line whose end is held inside a spline gets the Tangent there
# (mitcad#8057). In the Floating and the Docked layout. The steps are
# tools/ui-scripts/sketch-tangent-end-point.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-end-point-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-tangent-end-point.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tangent-end-point.mitcad-ui
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  "$cli" run "$here/ui-scripts/sketch-tangent-end-point.json" --save "$work/tangent-end-point.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/tangent-end-point.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "tangent end point driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver\|Tangent\|Constraint\|Added constraint" "$UI_LOG" | tail -40 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added constraint coincident ' "the end held on the other curve ($chrome)"
  ui_expect_log 'Tangent would apply at p' "the glyph at the picked or hovered end ($chrome)"
  ui_expect_log 'Tangent pick ' "the refused picks say why ($chrome)"
  ui_expect_log ' is held on ' "an end held on the circle already gets only the tangent ($chrome)"
  ui_expect_log 'TestDriver: done' "Tangent on a curve end point and a curve, in one undo step ($chrome)"
done
ui_finish 'UI sketch Tangent on a curve end point'
