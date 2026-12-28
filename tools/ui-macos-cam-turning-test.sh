#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam app/view/CamToolpathOverlay.cpp app/resources/layout/default.json
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/ core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-turning.mitcad-ui tools/ui-scripts/cam-turning.json
# CAM turning in the CNC group (mitcad#1869) on macOS, through the test
# driver (tools/ui-scripts/cam-turning.mitcad-ui, the same script as the
# Linux and Windows tests'): a lathe setup, five turning operations from
# their panels, Generate, Simulate and Post Process… to the Fanuc turning
# dialect, whose file is read here (the program number, the five
# operations, the end).
# Usage: tools/ui-macos-cam-turning-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-turning}"
UI_TIMEOUT=300
# A fresh work folder, as the Linux and Windows runners have: the output
# directory stays between runs, and a program left by the last one made the
# Save G-code dialog ask whether to replace it, a question the script does
# not answer (no "CAM post written").
rm -rf -- "${UI_OUT:?}/files"
mkdir -p "$UI_OUT/files"
FILE=$UI_OUT/files/setup1.nc
# A previous post must not trigger the save dialog's overwrite prompt.
rm -f -- "$FILE" || exit 1
"$2" run "$here/ui-scripts/cam-turning.json" --save "$UI_OUT/files/cam-turning.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_CAM_LIBRARY_DIR=$UI_OUT/files/cam-library \
  MITCAD_TEST_INPUT=$here/ui-scripts/cam-turning.mitcad-ui \
  ui_run_app cam-turning --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$UI_OUT/files/cam-turning.mitcad"
ui_expect_log 'TestDriver: done' 'a lathe setup, five turning operations, generate, simulate and post'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if [ ! -s "$FILE" ]; then
  ui_fail "no program written"
else
  [ "$(sed -n 1p "$FILE")" = "%" ] || ui_fail "the program does not start with the tape mark"
  [ "$(sed -n 2p "$FILE")" = "O1000 (SETUP 1)" ] || ui_fail "the program's number is not first"
  for name in "TURN FACING 1" "TURN ROUGHING 1" "TURN FINISHING 1" "THREADING 1" "PARTING OFF 1"; do
    grep -qxF "($name)" "$FILE" || ui_fail "no $name in the program"
  done
  [ "$(tail -n 2 "$FILE" | tr '\n' '|')" = "M30|%|" ] || ui_fail "the program does not end with M30 and the tape mark"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
