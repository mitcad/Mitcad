#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamProgramUnits.hpp app/cam/MainWindowCam.cpp tools/cli core/model/src/cam/setup_post.rs
# check-all sources: tools/ui-scripts/cam-program-units.mitcad-ui tools/ui-scripts/cam-default-machine.json
# New Setup's Program Units from the design's length unit (mitcad#3314) on
# macOS, through the test driver (tools/ui-scripts/cam-program-units.mitcad-ui,
# the same script as the Linux test's): Inches in an inch or foot design,
# Millimeters in a millimetre or centimetre one; an edit loads the setup's
# own units; New Setup takes the last setup's units when it chose them
# (mitcad#5152).
# Usage: tools/ui-macos-cam-program-units-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-program-units}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/cam-default-machine.json" --save "$UI_OUT/files/cam-program-units.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 MITCAD_CAM_LIBRARY_DIR=$UI_OUT/files/cam-library \
  MITCAD_TEST_INPUT=$here/ui-scripts/cam-program-units.mitcad-ui \
  ui_run_app cam-program-units --ui=qt --no-native-dialogs --no-recovery --no-mcp \
  --open "$UI_OUT/files/cam-program-units.mitcad"
ui_expect_log 'TestDriver: done' "Program Units from the design's unit, an edit's from the setup"
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
