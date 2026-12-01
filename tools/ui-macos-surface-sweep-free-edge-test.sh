#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/Command.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/surface-sweep-free-edge.mitcad-ui tools/ui-scripts/surface-sweep-free-edge.json
# Surface Sweep's Path takes a surface body's free edges (mitcad#2820):
# the shared input script tools/ui-scripts/surface-sweep-free-edge.mitcad-ui
# of tools/ui-surface-sweep-free-edge-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-surface-sweep-free-edge-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/surface-sweep-free-edge.json" \
  --save "$MITCAD_TEST_WORK/surface-sweep-free-edge.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/surface-sweep-free-edge.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app surface-sweep-free-edge --ui=qt --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/surface-sweep-free-edge.mitcad"
ui_expect_log '^Surface Sweep Path: 1 edge [[]edge [{]"at":\[20,5,5\]' 'a click takes the single free edge as the path'
ui_expect_log '^Editing F11 with Surface Sweep$' 'the sweep along a free edge opens in its panel'
ui_expect_log '^Edited F11' 'the edited sweep rebuilds'
ui_expect_log '^Surface Sweep Path: 1 edge [[]edge [{]"at":\[50,0,6\]' 'the trimmed surface cut edge is a path too'
ui_expect_log '^TestDriver: done' 'every step passed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Surface Sweep free edge assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Surface Sweep along free edges of unstitched and trimmed surfaces'
