#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/DrawingConstraints.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-ellipse-end-hold.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-ellipse-end-hold.json
# check-all sources: tools/ui-scripts/sketch-ellipse-end-hold-verify.py
# An ellipse's clicks held where they snapped (mitcad#6370, GitHub
# mitcad/Mitcad#1897) through the real UI, the input script
# tools/ui-scripts/sketch-ellipse-end-hold.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-ellipse-end-hold.json): the end
# of the major axis or the rim click on a line's midpoint, the end on a
# point, a line and the origin, whichever axis is the longer; the line
# dragged, the ellipse follows; nothing held without a snap or with Add
# constraints while drawing off. The captured sketches are checked by
# tools/ui-scripts/sketch-ellipse-end-hold-verify.py.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-ellipse-end-hold-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-ellipse-end-hold.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-ellipse-end-hold.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-ellipse-end-hold.json" --save "$work/drawing.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drawing.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'ellipse ends driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'ellipses drawn on midpoints, a point, a line, the origin and nothing'
python3 -I "$here/ui-scripts/sketch-ellipse-end-hold-verify.py" "$work" ||
  ui_fail 'the captured sketches do not show the ellipses held where their clicks snapped'
ui_finish 'UI sketch ellipse held where its clicks snapped'
