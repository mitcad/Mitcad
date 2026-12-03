#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/TestDriverViewPixels.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-solid-edges.mitcad-ui tools/ui-scripts/sketch-solid-edges.json
# Exposed sketch curves drawn solid (mitcad#3035, GitHub mitcad/Mitcad#1043)
# through the real UI, the shared input script
# tools/ui-scripts/sketch-solid-edges.mitcad-ui (also run by
# app.ui-macos-sketch-solid-edges, where the core profile draws wide lines
# as quads) on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-solid-edges.json): two fully constrained
# rectangles in a component, one centred on the other's upper edge, on a
# dark background (their halos) and drawn through the bodies; every edge
# read from the view's pixels solid in the curves' colour in the 3D view,
# while the sketch is edited and after Finish Sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-solid-edges-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-solid-edges.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-solid-edges.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-solid-edges.json" --save "$work/solid-edges.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/solid-edges.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch solid edges driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketches through the bodies: F1 8 curve(s)' 'the finished sketch and its two profiles drawn through the bodies'
ui_expect_log 'TestDriver: view line solid: ' 'the edges read from the view'
ui_expect_log 'Editing sketch F1 (Sketch1)' 'the sketch edited'
ui_expect_log 'TestDriver: done' 'exposed sketch edges solid'
# A lone pixel the step let through (a curve and its halo at one depth
# rounding apart), with the model point and the frame's pixels around it,
# shown in the test's own output whether it passed or not (mitcad#3035).
grep -E '^TestDriver: view line solid: .*other one' "$UI_LOG" | sed 's/^/note: /' || true
ui_finish 'UI sketch solid edges'
