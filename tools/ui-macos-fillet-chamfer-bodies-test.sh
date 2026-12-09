#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp core/model-api/src/lib.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/fillet-chamfer-bodies.mitcad-ui tools/ui-scripts/fillet-chamfer-bodies.json
# Fillet and Chamfer on the edges of two bodies in one command (mitcad#3829,
# GitHub mitcad/Mitcad#1338) in the Qt frontend on macOS, through the test
# driver (tools/ui-scripts/fillet-chamfer-bodies.mitcad-ui, the same script
# as the Linux and Windows tests'): one OK adds a chamfer or a fillet to
# each body as one undo step, a failure on the second body names it, Cancel
# adds nothing, an edit takes its own body only, and save and reopen keep
# each feature.
# Usage: tools/ui-macos-fillet-chamfer-bodies-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-fillet-chamfer-bodies}"
UI_TIMEOUT=360
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/fillet-chamfer-bodies.json" --save "$UI_OUT/files/fillet-chamfer-bodies.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
  MITCAD_TEST_INPUT=$here/ui-scripts/fillet-chamfer-bodies.mitcad-ui \
  ui_run_app fillet-chamfer-bodies --ui=qt --no-recovery --no-mcp --open "$UI_OUT/files/fillet-chamfer-bodies.mitcad"
ui_expect_log 'Preview Chamfer: failed: Body2: ' 'a chamfer too big for the second body names it'
ui_expect_log 'Chamfer: 2 features added as one undo step' 'OK adds a chamfer to each body'
ui_expect_log 'Fillet: 2 features added as one undo step' 'OK adds a fillet to each body of the selection'
ui_expect_log 'Preview Chamfer: not built: An edit changes the feature of one body' \
  'an edit takes the edges of its own body only'
ui_expect_log 'TestDriver: done' 'each body gets its own feature, undone and reopened as one'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Fillet and Chamfer add a feature to each body of the picks"
