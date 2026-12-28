#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamStockMaterials.cpp app/print/MachiningProperties.cpp tools/cli
# check-all sources: tools/ui-scripts/cam-stock-material.mitcad-ui tools/ui-scripts/cam-stock-material.json
# A setup's Stock Material is a material of the design (mitcad#7215) on
# macOS in Qt: the shared input script
# tools/ui-scripts/cam-stock-material.mitcad-ui (it says what it does) as
# tools/ui-cam-stock-material-test.sh runs it on Linux, in the Floating and
# in the Docked layout.
# Usage: tools/ui-macos-cam-stock-material-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=150
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
# The test's own CNC library, empty: MitCad's cutting data.
export MITCAD_CAM_LIBRARY_DIR=$MITCAD_TEST_WORK/cam-library
"$2" run "$here/ui-scripts/cam-stock-material.json" --save "$MITCAD_TEST_WORK/cam-stock-material.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  MITCAD_TEST_SETTLE_MS=150 MITCAD_TEST_INPUT=$here/ui-scripts/cam-stock-material.mitcad-ui \
    ui_run_app "cam-stock-material-$chrome" --ui=qt "--chrome=$chrome" --no-native-dialogs --no-recovery --no-mcp \
    --open "$MITCAD_TEST_WORK/cam-stock-material.mitcad"
  ui_expect_log '^TestDriver: done' "$chrome: From Body, picked by hand, none and one without cutting values"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: no failed driver assertion"
  if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
done
echo "PASS: CAM stock material in Qt on macOS"
