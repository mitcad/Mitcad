#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/browser-isolated-body-marker.mitcad-ui
# check-all sources: tools/ui-scripts/browser-isolated-body-marker.json
# The Browser's isolated body marker (mitcad#3604) on macOS, the same shared
# script as the Linux test's
# (tools/ui-scripts/browser-isolated-body-marker.mitcad-ui) in the Floating
# layout: Isolate from the view's menu marks the exact body rows isolated,
# Isolate Component the occurrence; the marker follows the eye, Unisolate,
# Undo and Redo; a body also not selectable has both markers, in Classic and
# on Right.
# Usage: tools/ui-macos-browser-isolated-body-marker-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-browser-isolated-body-marker}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/browser-isolated-body-marker.json" \
  --save "$UI_OUT/files/browser-isolated-body-marker.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/browser-isolated-body-marker.mitcad-ui \
  ui_run_app browser-isolated-body-marker --ui=qt --no-recovery --no-mcp --chrome=floating \
  --open "$UI_OUT/files/browser-isolated-body-marker.mitcad"
ui_expect_log 'TestDriver: done' 'the isolated body marker'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
