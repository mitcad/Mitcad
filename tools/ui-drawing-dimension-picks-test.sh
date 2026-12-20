#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-dimension-picks.mitcad-ui tools/ui-scripts/drawing-dimension-picks.json
# The drawing Dimension tool's and Re-attach's picks (mitcad#5674, GitHub
# mitcad/Mitcad#1771) through the real UI, the input script
# tools/ui-scripts/drawing-dimension-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-dimension-picks.json: a plate
# with rounded corners in a top view, a Linear Dimension 60 on it): D
# starts Dimension in the drawing only; the Type Tangent Far measures from
# a straight edge to a rounding's far side as the right-click menu's choice
# does (60), with the rounding picked first too, and Tangent Near (50); a
# right click after two picks offers Parallel to Edge and Perpendicular to
# Edge, the next click takes the edge (100), Cancel is the tool's Esc;
# Re-attach lists the ten Types, finishes Auto on a rounding alone by a
# middle click (a middle drag still pans) and by a click away (R10), and
# re-attaches with Parallel to Edge (a click on no straight edge refused,
# 100) and Tangent Far (60).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-dimension-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-dimension-picks.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-dimension-picks.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-dimension-picks.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'dimension picks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing pick: tangent far point: Tangent far point of ' 'Tangent Far takes the far tangent point'
ui_expect_log 'Drawing picked tangent point of the first pick: ' 'the rounding picked first takes its tangent point'
ui_expect_log 'Drawing tool menu chose perpendicular_to_edge' 'the right-click direction menu'
ui_expect_log 'Drawing Re-attach: middle click on annotation 1' 'a middle click finishes Auto Re-attach alone'
ui_expect_log 'Drawing Re-attach: no straight edge for the direction of annotation 1' 'the edge refused in words'
ui_expect_log 'Drawing Re-attach: tangent far point for pick 2 of annotation 1' 'Re-attach with Tangent Far'
ui_expect_log 'TestDriver: done' 'Tangent types, the D key, the direction menu, the middle click and the Re-attach types'
ui_finish 'UI drawing dimension picks'
