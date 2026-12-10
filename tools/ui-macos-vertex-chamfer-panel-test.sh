#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp core/model/src/features/chamfer.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/vertex-chamfer-panel.mitcad-ui tools/ui-scripts/vertex-chamfer-panel.json
# Chamfer's Type Vertex in the panel (mitcad#4022, after mitcad#3943) in the
# Qt frontend on macOS, through the test driver
# (tools/ui-scripts/vertex-chamfer-panel.mitcad-ui, the same script as the
# Linux and Windows tests'): a corner with Equal Distance and a corner with
# Three Distances are added from the panel, each reopened for an edit that
# loads its values and changes one, and save and reopen keep them.
# Usage: tools/ui-macos-vertex-chamfer-panel-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-vertex-chamfer-panel}"
UI_TIMEOUT=360
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/vertex-chamfer-panel.json" --save "$UI_OUT/files/vertex-chamfer-panel.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
  MITCAD_TEST_INPUT=$here/ui-scripts/vertex-chamfer-panel.mitcad-ui \
  ui_run_app vertex-chamfer-panel --ui=qt --no-recovery --no-mcp --open "$UI_OUT/files/vertex-chamfer-panel.mitcad"
ui_expect_log 'Panel Chamfer input vertices.0.distance at' 'Type Vertex shows the Vertices list'
ui_expect_log 'Added vertex chamfer on 1 vertex' 'OK adds a vertex chamfer'
ui_expect_log 'Editing F3 with Chamfer' 'the Three Distances chamfer reopens for an edit'
ui_expect_log 'Edited F2' 'the Equal Distance chamfer is edited'
ui_expect_log 'TestDriver: done' 'both corners added, edited, saved and reopened'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Chamfer Type Vertex adds and edits vertex chamfers"
