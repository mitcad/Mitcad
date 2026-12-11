#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/HoverReveal.cpp app/sketch/HoverReveal.hpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/framework/TestDriverSketch.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-hover-reveal-ends.mitcad-ui tools/ui-scripts/sketch-hover-reveal-ends.json
# The hover reveal of a sketch curve takes the constraints and dimensions
# of its own end and center points (mitcad#4297, GitHub mitcad/Mitcad#1457)
# through the real UI, the input script
# tools/ui-scripts/sketch-hover-reveal-ends.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-hover-reveal-ends.json): a rest
# on a construction line whose end is held on a circle and vertically level
# with the origin reveals both constraints and its length; a rest on the
# circle about the origin reveals the Coincident on it, not the origin's
# Vertical.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hover-reveal-ends-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-hover-reveal-ends.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
# A rest of 1.5 s and a linger of 5 s, as in ui-sketch-hover-reveal-test.sh.
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hover-reveal-ends.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-hover-reveal-ends.json" --save "$work/ends.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/ends.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch hover reveal ends driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch hover reveals c7: constraints k8 k9; dimensions k10; hidden kinds shown: none' 'a rest on the line reveals the constraints of its end'
ui_expect_log 'Sketch hover reveals c4: constraints k8; dimensions none; hidden kinds shown: none' 'a circle about the origin reveals the Coincident on it only'
ui_expect_log 'TestDriver: done' 'the hover reveal of a curve and its end points'
ui_finish 'UI sketch hover reveal ends'
