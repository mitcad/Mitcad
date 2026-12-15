#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/FieldClearance.cpp app/sketch/FieldClearance.hpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchTool.hpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/sketch-dimension-value-clear.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-dimension-value-clear.json
# Sketch Dimension's value kept off the second pick (mitcad#4689, GitHub
# mitcad/Mitcad#1552), through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-dimension-value-clear.json: a line and a
# point above its middle): with the line picked, the value stays on the
# pointer over empty space and is placed there; on the point it moves off
# it and the click picks the point; with the point under the box beside
# the pointer, the click places the value where the box was drawn; a point
# picked first shows no preview. The steps are
# tools/ui-scripts/sketch-dimension-value-clear.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dimension-value-clear-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-dimension-value-clear.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-dimension-value-clear.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-dimension-value-clear.json" --save "$work/value-clear.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/value-clear.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'value clear driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch Dimension preview moved off the pointer: p' 'the value box moves off a point under it'
ui_expect_log 'Sketch Dimension value placed off the pointer, where its box was drawn' \
  'a click places the value where its box was drawn'
grep -Eq 'Added dimension k[0-9]+ length ' "$UI_LOG" ||
  { ui_fail 'no length placed over empty space'; exit 1; }
echo 'ok   over empty space the value stays on the pointer and is placed there'
grep -Eq 'Added dimension k[0-9]+ point_line_distance ' "$UI_LOG" ||
  { ui_fail 'the point under the value box was not picked'; exit 1; }
echo 'ok   the point under the value box is picked by the click'
ui_expect_log 'TestDriver: done' 'Sketch Dimension value off the second pick'
ui_finish 'UI sketch dimension value clear'
