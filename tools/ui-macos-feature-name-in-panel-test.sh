#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FeatureName.hpp app/framework/FeatureNameField.cpp app/framework/FeatureNameField.hpp
# check-all sources: app/framework/CommandSessionName.cpp app/framework/CommandSession.cpp app/framework/CommandPanelHeader.cpp
# check-all sources: app/MainWindowSketchName.cpp app/MainWindowSketchCancel.cpp app/sketch/SketchPalette.cpp tools/cli
# check-all sources: tools/ui-scripts/feature-name-in-panel.mitcad-ui tools/ui-scripts/feature-name-in-panel.json
# A feature named in its command's panel and a sketch in the Sketch Palette
# (mitcad#6699, GitHub mitcad/Mitcad#1925) in the Qt frontend on macOS: the
# shared steps tools/ui-scripts/feature-name-in-panel.mitcad-ui, in the
# Floating and the Docked layout, as tools/ui-feature-name-in-panel-test.sh
# (Linux) and tools/ui-windows-feature-name-in-panel-test.ps1 (Windows).
# Usage: bash tools/ui-macos-feature-name-in-panel-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-feature-name-in-panel}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=180
for chrome in floating docked; do
  # A design of its own for each layout.
  design=$MITCAD_TEST_WORK/names-$chrome.mitcad
  "$cli" run "$here/ui-scripts/feature-name-in-panel.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/feature-name-in-panel.mitcad-ui \
    ui_run_app "feature-name-in-panel-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome --open "$design"
  ui_expect_log '^Extrude: named Main block in its panel$' "$chrome: an Extrude named as it is made"
  ui_expect_log '^Sketch named Base lines in its palette$' "$chrome: a new sketch named in the Sketch Palette"
  ui_expect_log '^Sketch named Guide lines in its palette$' "$chrome: a sketch renamed as it is edited"
  ui_expect_log 'TestDriver: done' "$chrome: every name on the timeline, one undo step each, Cancel keeps them"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: feature name in its panel; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: feature name in its panel; evidence in $UI_OUT"
