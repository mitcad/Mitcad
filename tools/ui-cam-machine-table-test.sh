#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamMachineTable.cpp app/cam/CamTable.cpp app/view/CamTableOverlay.cpp core/cam/src/table.rs core/model/src/document/cam/table.rs
# check-all sources: tools/ui-scripts/cam-machine-table.mitcad-ui tools/ui-scripts/cam.json
# The machine's table (FX1, docs/cam.md "The machine's table"): a grid
# plate given in Edit Machine, the toolpath still up to date, drawn under
# the stock in Simulate and gone when it closes
# (tools/ui-scripts/cam-machine-table.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the
# pictures of the page and the player.
# Usage: tools/ui-cam-machine-table-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-machine-table.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
"$CLI" run "$here/ui-scripts/cam.json" --save "$WORK/cam.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
# A table part for Choose File…: 300 x 200 x 40 with a stop, drawn Y up.
cat > "$WORK/table.json" << 'JSON'
[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [500, 0], "length": 300, "width": 40,
  "height": 200, "operation": "new_body"}},
 {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [500, 40], "length": 20, "width": 30,
  "height": 60, "operation": "new_body"}}]
JSON
{ "$CLI" run "$WORK/table.json" --save "$WORK/table.mitcad" &&
  "$CLI" export "$WORK/table.mitcad" "$WORK/my-table.step"; } >> "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the table's part"; exit 1; }
mkdir -p "$WORK/cam-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-machine-table.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -z "${UI_SHOTS:-}" ] || cp "$WORK"/*.png "$UI_SHOTS"/
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM machine table driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the table set, the toolpath kept, drawn in Simulate, gone after"
ui_finish "UI CAM machine table: Edit Machine's Table page, the table under the stock in Simulate"
