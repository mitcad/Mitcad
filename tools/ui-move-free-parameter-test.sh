#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: core/model/src/features/moves.rs tools/cli
# Move/Copy's Free Move keeps a parameter in its distances (mitcad#4583;
# GitHub mitcad/Mitcad#1601), the input script
# tools/ui-scripts/move-free-parameter.mitcad-ui: a Free Move of a body
# with X Distance the 50 mm parameter dist moves it 50 mm, dist set to
# 100 mm moves it 100 mm, the timeline edit shows dist, an expression
# typed there follows dist, undo and redo, and OK without changes keeps
# dist (the saved design checked with
# tools/ui-scripts/move-free-parameter-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-free-parameter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-move-free-parameter.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-free-parameter.mitcad-ui
"$CLI" run "$here/ui-scripts/move-free-parameter.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Free Move parameter driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the parameter kept in the Free Move, its change, the edit and undo'
"$CLI" run "$here/ui-scripts/move-free-parameter-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'the saved Free Move did not keep the parameter'
ui_finish 'UI Move/Copy Free Move keeps parameters'
