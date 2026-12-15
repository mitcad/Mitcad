#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/moves.rs tools/cli
# Move/Copy's Free Move Pivot (mitcad#4926; GitHub mitcad/Mitcad#1673),
# the input script tools/ui-scripts/move-free-pivot.mitcad-ui: Middle by
# default with the handles at the middle of what moves; Point, a picked
# construction point, turns the body about it and the edit shows it
# again; Component Origin turns a body about its component's origin and
# a placed component about its own origin, moved along the parent's X in
# the same Move (the saved design checked with
# tools/ui-scripts/move-free-pivot-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-free-pivot-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-move-free-pivot.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-free-pivot.mitcad-ui
"$CLI" run "$here/ui-scripts/move-free-pivot.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Free Move pivot driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Middle, Point and Component Origin of a body and of a placed component'
"$CLI" run "$here/ui-scripts/move-free-pivot-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'the saved Free Moves did not keep their Pivot'
ui_finish 'UI Move/Copy Free Move Pivot'
