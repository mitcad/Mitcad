#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-api/src/cam.rs core/cam tools/cli
# check-all sources: tools/ui-scripts/cam-richauto.mitcad-ui tools/ui-scripts/cam-richauto.json
# The RichAuto DSP controller (mitcad#6457, docs/cam.md "Post-processors"),
# the shared input script tools/ui-scripts/cam-richauto.mitcad-ui (also run
# by tools/ui-windows-cam-richauto-test.ps1 and
# tools/ui-macos-cam-richauto-test.sh) on a router with two tools changed
# by hand (tools/ui-scripts/cam-richauto.json), in the Floating and the
# Docked layout: chosen for a setup and for the machine, Post Process… of
# the setup refused in words, of one operation and of the setup with a
# tool changer written, and Save as My Post's copy writing the same
# program.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-richauto-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-richauto.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-richauto.mitcad-ui
ui_start_display

# richauto NAME LAYOUT: the script's steps in one layout, on a new copy of
# the design in a folder of its own, and the programs it wrote.
richauto() {
  local name=$1 files=$WORK/$2 file
  echo "=== RichAuto DSP, $name"
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$CLI" run "$here/ui-scripts/cam-richauto.json" --save "$files/router.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$files/router.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the RichAuto DSP driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: chosen for the setup and the machine, refused, posted, copied"
  for file in facing setup mine; do
    [ -s "$files/$file.cnc" ] || ui_fail "$name: no $file.cnc written"
    [ "$(tail -n 1 "$files/$file.cnc")" = M30 ] || ui_fail "$name: $file.cnc does not end with M30"
  done
  grep -qxF '(Tool 1: 10 mm flat end mill)' "$files/facing.cnc" ||
    ui_fail "$name: Facing 1's program does not name its tool"
  grep -qxF '(Facing 2)' "$files/facing.cnc" && ui_fail "$name: Facing 1's program has Facing 2 in it"
  [ "$(grep -xE 'T[0-9]+' "$files/setup.cnc" | tr '\n' ' ')" = 'T1 T2 ' ] ||
    ui_fail "$name: the setup's program does not change to tool 1 and then tool 2"
  cmp "$files/setup.cnc" "$files/mine.cnc" || ui_fail "$name: the copied post writes another program"
}

richauto "Floating" floating
if ui_layout_part docked; then
  richauto "Docked" docked
fi
ui_finish "UI CAM RichAuto DSP: chosen, refused by hand, posted and copied in both layouts"
