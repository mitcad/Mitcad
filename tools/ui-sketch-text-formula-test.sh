#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchModel.cpp app/sketch/SketchPlaces.cpp app/commands/SketchCommands.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-text-formula.mitcad-ui tools/ui-scripts/sketch-text-formula.json
# check-all sources: tools/ui-scripts/sketch-text-formula-check.json
# A sketch text's Height and Position X as formulas (mitcad#4328, cloud
# report #1640), the input script tools/ui-scripts/sketch-text-formula.mitcad-ui:
# Edit Text takes a user parameter into Height and a formula into Position
# X, and shows both again when opened again. The QR Code tool takes a user
# parameter into Module Size and formulas into Corner X and Y, and Edit QR
# Code shows them (mitcad#4390). The saved sketch keeps them: its text and
# its code follow the parameters, and move and grow when they change
# (tools/ui-scripts/sketch-text-formula-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-text-formula-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-text-formula.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-text-formula.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-text-formula.json" --save "$WORK/text.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/text.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch text formula driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Edit Text and the QR Code tool kept the formulas'
"$CLI" run "$here/ui-scripts/sketch-text-formula-check.json" --open "$WORK/text.mitcad" ||
  ui_fail 'the saved text does not follow its parameters'
ui_finish 'UI sketch text formulas'
