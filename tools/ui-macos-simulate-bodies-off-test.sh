#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_bodies_off.rs
# check-all sources: tools/ui-scripts/simulate-bodies-off.mitcad-ui tools/ui-scripts/simulate-bodies-off.json
# A body taken off a study in Edit Study (mitcad#7014) in the Qt frontend on
# macOS, in the Floating layout and the Docked toolbar: the shared steps
# tools/ui-scripts/simulate-bodies-off.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/simulate-bodies-off.json):
# a body with a study material and a mesh size of its own is taken off a static
# study in Edit Study: the panel says that they go, OK takes them off with it
# and one Undo brings the body and both back.
# As tools/ui-simulate-bodies-off-test.sh (Linux) and
# tools/ui-windows-simulate-bodies-off-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-bodies-off-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-bodies-off}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/bodies-off.mitcad
"$cli" run "$here/ui-scripts/simulate-bodies-off.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/bodies-off-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bodies-off.mitcad-ui \
    ui_run_app "simulate-bodies-off-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a body leaves its study with its own settings, the panel says which, and Undo brings them back"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: a body taken off a study; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: a body taken off a study; evidence in $UI_OUT"
