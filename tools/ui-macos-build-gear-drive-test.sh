#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildGearDriveCommand.cpp app/commands/BuildCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model-api/src/gear_drives.rs tools/cli tools/ui-scripts/build-gear-drive.json
# Gear Drive (mitcad#2608) on macOS, through the test driver
# (tools/ui-scripts/build-gear-drive-<type>.mitcad-ui, the same scripts as
# the Linux and Windows tests'), one application per type on a design of
# one shaft made here: each drive placed on the shaft's axis, its ratios in
# the note, a set that cannot be made refused in words, OK making it in one
# undo step; the planetary set also opened again from its sun.
# Usage: tools/ui-macos-build-gear-drive-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-gear-drive}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
"$2" run "$here/ui-scripts/build-gear-drive.json" --save "$files/shaft.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for type in planetary train rack bevel worm crown; do
  MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-gear-drive-$type.mitcad-ui \
    ui_run_app "build-gear-drive-$type" --ui=qt --no-recovery --no-mcp --open "$files/shaft.mitcad"
  case $type in
  planetary)
    ui_expect_log 'Added gear drive \(planetary\), ratio 5\.333' 'a planetary set made on the shaft'
    ui_expect_log 'Edited gear drive Planetary Drive \(planetary\), ratio 4\.5' 'opened again from its sun and made again'
    ;;
  train)
    ui_expect_log 'Added gear drive \(gear_train\), ratio 6' 'a compound train made on the shaft'
    ;;
  rack)
    ui_expect_log 'Added gear drive \(rack_pinion\), travel 125\.664 mm per turn' 'a rack and pinion made on the shaft'
    ;;
  bevel)
    ui_expect_log 'Added gear drive \(bevel_pair\), ratio 1\.5' 'a bevel pair made on the shaft'
    ;;
  worm)
    ui_expect_log 'Added gear drive \(worm_drive\), ratio 30' 'a worm drive made on the shaft in a housing'
    ;;
  crown)
    ui_expect_log 'Added gear drive \(crown_drive\), ratio 2' 'a crown drive made on the shaft in a housing'
    ;;
  esac
  ui_expect_log 'TestDriver: done' "the $type script ran to its end"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($type)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-gear-drive'
