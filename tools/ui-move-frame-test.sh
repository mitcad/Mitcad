#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/moves.rs core/model/src/features/coordinate_system.rs tools/cli
# Move/Copy's Coordinate System to Coordinate System (mitcad#3223), the
# input script tools/ui-scripts/move-frame.mitcad-ui: an edit of a move of
# a small block from a frame at its top corner onto a coordinate system on
# a bigger block shows the start frame's point, axes and flips and the
# target frame picked whole; Flip Target Z, a Target Angle and a Target
# Offset (mitcad#3432) and OK, the saved design (checked with
# tools/ui-scripts/move-frame-check.json) has them and the small block
# where the turned, offset frame puts it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-frame-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-move-frame.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-frame.mitcad-ui
"$CLI" run "$here/ui-scripts/move-frame.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Move/Copy frame to frame driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the edit with Flip Target Z, an angle and an offset'
"$CLI" run "$here/ui-scripts/move-frame-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'the flip, angle and offset of the target frame did not move the block'
ui_finish 'UI Move/Copy Coordinate System to Coordinate System'
