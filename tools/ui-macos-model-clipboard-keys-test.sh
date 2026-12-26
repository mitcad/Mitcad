#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowClipboardKeys.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/KeyPosition.cpp
# check-all sources: app/sketch/SketchClipboard.cpp app/files/LockController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/model-clipboard-keys.mitcad-ui tools/ui-scripts/model-clipboard-keys.json
# check-all sources: tools/ui-scripts/model-clipboard-keys-owner.json
# The Copy and Paste keys of components and bodies (mitcad#6585) on macOS,
# Command+C and Command+V (the driver's ctrl is Command): the shared steps
# tools/ui-scripts/model-clipboard-keys.mitcad-ui, as
# tools/ui-model-clipboard-keys-test.sh runs them on Linux.
# Usage: bash tools/ui-macos-model-clipboard-keys-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-model-clipboard-keys}"
# The read-only window's design is one that another computer edits.
export MITCAD_DESIGN_LOCKS=1
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
cp "$here/ui-scripts/model-clipboard-keys-owner.json" "$MITCAD_TEST_WORK/owner.json"
"$cli" run "$here/ui-scripts/model-clipboard-keys.json" --save "$MITCAD_TEST_WORK/model-clipboard-keys.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$here/ui-scripts/model-clipboard-keys.mitcad-ui \
  ui_run_app model-clipboard-keys --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/model-clipboard-keys.mitcad"
ui_expect_log 'Pasted 2 components as one step' 'Command+V pastes two components, one undo step'
ui_expect_log 'TestDriver: quit' 'every step ran'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Copy and Paste keys; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Copy and Paste keys; evidence in $UI_OUT"
