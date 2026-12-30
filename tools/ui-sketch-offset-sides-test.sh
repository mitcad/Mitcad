#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: app/framework/CommandPanel.cpp tools/ui-scripts/sketch-offset-sides.mitcad-ui
# Sketch Offset's Direction (mitcad#3215), the input script
# tools/ui-scripts/sketch-offset-sides.mitcad-ui: a line offset Two Sides
# previews both sides (3 mm below, 5 mm above) and Symmetric 3 mm on each,
# OK keeps the pair, and Edit Offset picked by either side opens the pair
# from that side and changes one side's distance only; Edit Offset's
# Direction then makes the pair One Side and that offset Symmetric again
# (mitcad#3374). Both panels name their lengths Offset Distance and, for Two
# Sides, Offset Distance 2 (mitcad#7915, GitHub mitcad/Mitcad#2088), in the
# Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-sides-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-offset-sides.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$WORK/workflow.mitcad-ui
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-offset-sides.mitcad-ui" > "$MITCAD_TEST_INPUT"
"$CLI" run "$here/ui-scripts/sketch-offset-sides.json" --save "$WORK/offset.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$WORK/offset.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch Offset Direction driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Offset previews and keeps both sides, Edit Offset opens the pair from either side and switches its Direction, their lengths named Offset Distance ($layout)"
done
ui_finish 'UI sketch Offset to both sides'
