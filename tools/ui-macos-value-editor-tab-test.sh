#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandPresenter.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/value-editor-tab.mitcad-ui tools/ui-scripts/value-editor-tab.json
# Tab and Shift+Tab in the 3D View's value editor follow the panel's own
# order (mitcad#5623, mitcad#5662) in the Qt frontend on macOS: the shared
# steps tools/ui-scripts/value-editor-tab.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/value-editor-tab.json, one construction
# point). Points from Coordinates: X, Tab, Y, Tab, Z typed without a click,
# each value opening the editor at its arrow, Shift+Tab back to Y; a second
# row the same from its X arrow; OK adds both points at the typed
# coordinates. In the Floating and the Docked layout, as
# tools/ui-value-editor-tab-test.sh (Linux) and
# tools/ui-windows-value-editor-tab-test.ps1 (Windows).
# Usage: bash tools/ui-macos-value-editor-tab-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-value-editor-tab}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
for chrome in floating docked; do
  # A design of its own for each layout.
  design=$MITCAD_TEST_WORK/value-editor-tab-$chrome.mitcad
  "$cli" run "$here/ui-scripts/value-editor-tab.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/value-editor-tab.mitcad-ui \
    ui_run_app "value-editor-tab-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome --open "$design"
  ui_expect_log '^Value box Points from Coordinates Tab: points[.]0[.]x -> points[.]0[.]y \(its panel field\)$' \
    "$chrome: Tab in X's editor gives Y's field the keyboard"
  ui_expect_log '^Value box Points from Coordinates points[.]0[.]y opened by typing: 2$' \
    "$chrome: Y typed after Tab opens the editor at Y's arrow"
  ui_expect_log '^Value box Points from Coordinates Shift[+]Tab: points[.]0[.]z -> points[.]0[.]y \(its panel field\)$' \
    "$chrome: Shift+Tab goes back to Y"
  ui_expect_log '^Value box Points from Coordinates Tab: points[.]1[.]y -> points[.]1[.]z \(its panel field\)$' \
    "$chrome: the second row the same"
  ui_expect_log '^Points from Coordinates: 2 features added as one undo step$' "$chrome: OK adds both points"
  ui_expect_log 'TestDriver: done' "$chrome: the points at the typed coordinates"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: all assertions passed"
  ui_expect_no_log 'OCCT view event failed' "$chrome: no view event failed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: value editor Tab; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: value editor Tab; evidence in $UI_OUT"
