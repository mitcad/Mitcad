#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-richauto.mitcad-ui tools/ui-scripts/cam-richauto.json
# The RichAuto DSP controller (mitcad#6457) on macOS, through the test
# driver (tools/ui-scripts/cam-richauto.mitcad-ui, the same script as the
# Linux and Windows tests'), in the Floating and the Docked layout: chosen
# for a setup and for the machine, Post Process… of the setup refused in
# words, of one operation and of the setup with a tool changer written, and
# Save as My Post's copy writing the same program.
# Usage: tools/ui-macos-cam-richauto-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cam-richauto}"
UI_TIMEOUT=180
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run LAYOUT: the shared steps on a new copy of the design in a folder of
# its own, and the programs they wrote. The folder is made anew: a program
# left by the last run would make the save dialog ask to replace it.
run() {
  local work=${UI_OUT:?}/files-$1 file
  echo "--- $1"
  rm -rf -- "${UI_OUT:?}/files-$1"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/cam-richauto.json" --save "$work/router.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($1)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_CAM_LIBRARY_DIR=$work/cam-library \
    MITCAD_TEST_INPUT=$here/ui-scripts/cam-richauto.mitcad-ui \
    ui_run_app "cam-richauto-$1" --ui=qt --no-native-dialogs --no-recovery --no-mcp --chrome="$1" \
    --open "$work/router.mitcad"
  ui_expect_log 'TestDriver: done' "chosen for the setup and the machine, refused, posted, copied ($1)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($1)"
  for file in facing setup mine; do
    [ "$(tail -n 1 "$work/$file.cnc" 2> /dev/null)" = M30 ] || ui_fail "$file.cnc does not end with M30 ($1)"
  done
  grep -qxF '(Tool 1: 10 mm flat end mill)' "$work/facing.cnc" ||
    ui_fail "Facing 1's program does not name its tool ($1)"
  grep -qxF '(Facing 2)' "$work/facing.cnc" && ui_fail "Facing 1's program has Facing 2 in it ($1)"
  [ "$(grep -xE 'T[0-9]+' "$work/setup.cnc" | tr '\n' ' ')" = 'T1 T2 ' ] ||
    ui_fail "the setup's program does not change to tool 1 and then tool 2 ($1)"
  cmp "$work/setup.cnc" "$work/mine.cnc" || ui_fail "the copied post writes another program ($1)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS CAM RichAuto DSP'
