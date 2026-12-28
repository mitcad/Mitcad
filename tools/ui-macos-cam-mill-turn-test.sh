#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam app/view/CamToolpathOverlay.cpp app/resources/layout/default.json
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/ core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-mill-turn.mitcad-ui tools/ui-scripts/cam-mill-turn.json
# CAM mill-turn in the CNC group (mitcad#2067) on macOS, through the test
# driver (tools/ui-scripts/cam-mill-turn.mitcad-ui, the same script as the
# Linux and Windows tests'): a lathe setup with live tools, Turn Facing and
# a Drill on the face from their panels, a pocket on the face and a cross
# hole on the diameter, Generate, Simulate and Post Process… to the Fanuc
# turning dialect, whose file is read here (the four operations, the end).
# Usage: tools/ui-macos-cam-mill-turn-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-mill-turn}"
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
"$2" run "$here/ui-scripts/cam-mill-turn.json" --save "$UI_OUT/files/cam-mill-turn.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_CAM_LIBRARY_DIR=$UI_OUT/files/cam-library \
  MITCAD_TEST_INPUT=$here/ui-scripts/cam-mill-turn.mitcad-ui \
  ui_run_app cam-mill-turn --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$UI_OUT/files/cam-mill-turn.mitcad"
ui_expect_log 'TestDriver: done' 'a lathe setup, turning and live tool operations, generate, simulate and post'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if [ ! -s "$FILE" ]; then
  ui_fail "no program written"
else
  [ "$(sed -n 1p "$FILE")" = "%" ] || ui_fail "the program does not start with the tape mark"
  for name in "TURN FACING 1" "DRILL 1" "POCKET 1" "DRILL 2"; do
    grep -qxF "($name)" "$FILE" || ui_fail "no $name in the program"
  done
  [ "$(tail -n 2 "$FILE" | tr '\n' '|')" = "M30|%|" ] || ui_fail "the program does not end with M30 and the tape mark"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
