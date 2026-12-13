#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CurveOnFaceInsert.cpp core/model/src/features/curve_on_face.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face-linked.mitcad-ui tools/ui-scripts/curve-on-face-linked.json
# Curve on Face on another component's face, held at another component's
# curve (mitcad#4183), through the real UI: the shared input script
# tools/ui-scripts/curve-on-face-linked.mitcad-ui (also run by
# tools/ui-windows-curve-on-face-linked-test.ps1) on a placed component's
# block with a curve on its top that mitcad-cli makes
# (tools/ui-scripts/curve-on-face-linked.json). From the root: two points
# clicked on the component's top, a third inserted between them by a click
# on the curve, the start held Tangent to the component's curve (linked);
# OK adds it with the points in their order, the edit reopens with them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-on-face-linked-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-curve-on-face-linked.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face-linked.mitcad-ui
design=$work/curve-on-face-linked.mitcad
"$cli" run "$here/ui-scripts/curve-on-face-linked.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-on-face-linked driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Curve on Face: point 2 inserted at ' 'a click on the curve on the other component'"'"'s face inserted a point between two'
ui_expect_log 'Added curve on face through 3 points, start tangent' 'the curve was added with its start held at the other component'"'"'s curve'
ui_expect_log 'Curve on Face: loaded 3 points, start tangent, end free' 'the edit reopened with them'
ui_expect_log 'Edited F4' 'a point dragged in the reopened edit on the other component'"'"'s face was kept (mitcad#4559)'
ui_expect_log 'TestDriver: done' 'Curve on Face across components (mitcad#4183): every step of the script'
ui_finish 'UI curve-on-face-linked'
