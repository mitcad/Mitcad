#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/view/SimulationGlyphsOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: tools/ui-scripts/simulate-overlays.mitcad-ui tools/ui-scripts/simulate-overlays.json
# Glyphs drawn while a support's or a load's panel is open, and what is drawn
# over the results (mitcad#6728) in the Qt frontend on macOS: the shared steps
# tools/ui-scripts/simulate-overlays.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/simulate-overlays.json).
# As tools/ui-simulate-overlays-test.sh (Linux) and
# tools/ui-windows-simulate-overlays-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-overlays-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-overlays}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w # closes Settings, whose choices are kept at once
design=$MITCAD_TEST_WORK/simulate-overlays.mitcad
"$cli" run "$here/ui-scripts/simulate-overlays.json" --save "$design" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/simulate-overlays.mitcad-ui \
  ui_run_app "simulate-overlays" --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' \
  "glyphs as they are made, the animation without marks, and what is drawn over the results"
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "all assertions passed"
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Simulate overlays; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Simulate overlays; evidence in $UI_OUT"
