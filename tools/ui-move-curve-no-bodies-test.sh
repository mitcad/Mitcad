#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/browser/BrowserController.cpp
# check-all sources: core/model/src/features/moves.rs core/model/src/features/blend_curve.rs tools/cli
# check-all sources: tools/ui-scripts/move-curve-no-bodies.mitcad-ui
# check-all sources: tools/ui-scripts/move-curve-no-bodies.json
# Move/Copy in a design with no body (mitcad#4332, MitCad Cloud report
# #1644), the input script tools/ui-scripts/move-curve-no-bodies.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/move-curve-no-bodies.json:
# a sketch with an arc and a Helix Curve, nothing else): Move/Copy is
# enabled, the Helix Curve's Browser row offers it, and it moves the helix
# 20 mm up (the saved design checked with
# tools/ui-scripts/move-curve-no-bodies-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-curve-no-bodies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-move-curve-no-bodies.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/move-curve-no-bodies.mitcad-ui
"$CLI" run "$here/ui-scripts/move-curve-no-bodies.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail 'the design could not be made'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Move/Copy of a curve driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Command Move/Copy started' 'Move/Copy is enabled in a design with no body'
ui_expect_log 'Move/Copy Objects: 1 feature' "the Helix Curve's Browser row offers Move/Copy with the helix"
ui_expect_log 'TestDriver: done' 'every step passed'
"$CLI" run "$here/ui-scripts/move-curve-no-bodies-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'Move/Copy did not move the Helix Curve 20 mm up'
ui_finish 'UI Move/Copy of a Helix Curve with no body'
