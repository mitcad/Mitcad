#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamPattern.cpp app/cam/CamPatterns.cpp app/cam/CamPatterns.hpp
# check-all sources: core/cam/src/pattern.rs core/model/src/cam core/model-cam/src/document/cam/patterns.rs tools/cli
# check-all sources: tools/ui-scripts/cam-pattern-axis.mitcad-ui tools/ui-scripts/cam-pattern-axis.json
# Toolpath patterns by picks in the view (mitcad#7227) on macOS, through the
# test driver (tools/ui-scripts/cam-pattern-axis.mitcad-ui, the same script as
# the Linux test's): a row along a picked edge, its quantity a parameter,
# then the same operations round a pin's axis.
# Usage: tools/ui-macos-cam-pattern-axis-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-pattern-axis}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/cam-pattern-axis.json" --save "$UI_OUT/files/cam-pattern-axis.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_CAM_LIBRARY_DIR=$UI_OUT/files/cam-library \
  MITCAD_TEST_INPUT=$here/ui-scripts/cam-pattern-axis.mitcad-ui \
  ui_run_app cam-pattern-axis --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$UI_OUT/files/cam-pattern-axis.mitcad"
ui_expect_log 'TestDriver: done' 'a row along a picked edge, its quantity a parameter, and copies turned about a picked axis'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
