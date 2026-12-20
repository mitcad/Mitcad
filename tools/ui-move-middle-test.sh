#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/JointCommands.cpp app/view/PointPickCueView.cpp
# check-all sources: app/framework/CommandSessionHover.cpp core/model/src/features/moves.rs tools/cli
# check-all sources: tools/ui-scripts/move-middle.mitcad-ui tools/ui-scripts/move-middle.json
# Move/Copy's points on edges and faces, and Point to Point from the middle
# of what moves (mitcad#5474, GitHub mitcad/Mitcad#1752), the input script
# tools/ui-scripts/move-middle.mitcad-ui on a pedestal whose column of four
# panels is a rigid group: Origin Point over a straight edge shows Edge
# midpoint at its middle; with Origin Middle, Target Point over the base's
# top face shows Face center at its middle; OK, and the saved design
# (checked with tools/ui-scripts/move-middle-check.json) has the move from
# the middle and the whole column moved, its middle onto the face's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-middle-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-move-middle.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-middle.mitcad-ui
"$CLI" run "$here/ui-scripts/move-middle.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Move/Copy middle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Point to Point from the middle onto a face center'
"$CLI" run "$here/ui-scripts/move-middle-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'Origin Middle did not move the column from its middle onto the face center'
ui_finish 'UI Move/Copy Point to Point from the middle'
