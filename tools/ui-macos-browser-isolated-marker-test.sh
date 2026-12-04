#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-isolated-marker.mitcad-ui tools/ui-scripts/browser-isolated-marker.json
# The Browser's isolated component marker (mitcad#3243) on macOS, the same
# shared script as the Linux test's
# (tools/ui-scripts/browser-isolated-marker.mitcad-ui) in the Floating
# layout: only the occurrences isolated themselves are marked, left of the
# eye in Classic and on Right, clear of the eye and the name; the marker
# stays while the eye or a parent hides the row, and follows Unisolate,
# Undo and Redo.
# Usage: tools/ui-macos-browser-isolated-marker-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-browser-isolated-marker}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/browser-isolated-marker.json" --save "$UI_OUT/files/browser-isolated-marker.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/browser-isolated-marker.mitcad-ui \
  ui_run_app browser-isolated-marker --ui=qt --no-recovery --no-mcp --chrome=floating \
  --open "$UI_OUT/files/browser-isolated-marker.mitcad"
ui_expect_log 'TestDriver: done' 'the isolated component marker'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
