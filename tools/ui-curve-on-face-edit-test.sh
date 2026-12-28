#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/framework/CommandSessionHover.cpp core/model/src/features/curve_on_face.rs core/model/src/document/datums.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face-edit.mitcad-ui tools/ui-scripts/curve-on-face-edit.json
# Curve on Face edited like a spline (mitcad#4145) through the real UI: the
# shared input script tools/ui-scripts/curve-on-face-edit.mitcad-ui (also
# run by tools/ui-windows-curve-on-face-edit-test.ps1) on a block with two
# curves on its top that mitcad-cli makes
# (tools/ui-scripts/curve-on-face-edit.json). Two points clicked, a third
# inserted by a click on the curve between them, dragged along the top, the
# start held Tangent to one curve and marked at that curve's end, the last
# point dragged onto the other curve's start, where it snaps, Coincident,
# then Tangent (mitcad#4413); OK adds it, the edit reopens with them; a
# point dragged in the reopened edit is kept (mitcad#4559); the start is
# marked back at its click once Free.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-on-face-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-on-face-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face-edit.mitcad-ui
design=$work/curve-on-face-edit.mitcad
"$cli" run "$here/ui-scripts/curve-on-face-edit.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-on-face-edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Curve on Face: point 2 inserted at ' 'a click on the curve inserted a point between two'
ui_expect_log 'Curve on Face: point 2 dragged to ' 'a point was dragged along the face'
ui_expect_log 'Curve on Face: point 3 snapped onto ' 'the last point snapped onto the other curve (mitcad#4413)'
ui_expect_log 'Added curve on face through 3 points, start tangent, end tangent' 'the curve was added with its held ends'
ui_expect_log 'Curve on Face: loaded 3 points, start tangent, end tangent' 'the edit reopened with them'
ui_expect_log 'Edited F5' 'a point dragged in the reopened edit was kept (mitcad#4559)'
ui_expect_log 'TestDriver: done' 'Curve on Face edited like a spline (mitcad#4145): every step of the script'
ui_finish 'UI curve-on-face-edit'
