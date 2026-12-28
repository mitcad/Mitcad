#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountCard.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/MainWindow.cpp
# check-all sources: core/model-build/src/mount_dissolve.rs core/model-build/src/mount_cell.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/timeline-mount-cell.mitcad-ui tools/ui-scripts/build-mount.json
# check-all sources: tools/ui-scripts/timeline-mount-sets.mitcad-ui tools/ui-scripts/timeline-mount-series.mitcad-ui
# check-all sources: app/browser/MountRows.cpp core/model-build/src/mount_sets.rs app/commands/BuildMountCommand.cpp
# A Build mount's timeline cell (mitcad#4578) on macOS, through the test
# driver (tools/ui-scripts/timeline-mount-cell.mitcad-ui, the same script
# as the Windows test's), on the Mount Component test's design and
# library: one cell for the mount, a click editing it, the list of what it
# contains over the cell, a row's warning, the mount dissolved before its
# joint is edited on its own, Cancel and Undo bringing it back.
# The steps may be another script for the same design: timeline-mount-sets
# or timeline-mount-series (mitcad#7328: the mounts of one operation).
# Usage: tools/ui-macos-timeline-mount-cell-test.sh <app> <mitcad-cli> [output directory] [steps]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 4 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory] [steps]" >&2
  exit 2
fi
steps=${4:-timeline-mount-cell}
ui_init "$1" "${3:-ui-macos-$steps}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$lib/profiles" &&
    "$2" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" &&
    cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test part' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/$steps.mitcad-ui \
  ui_run_app "$steps" --ui=qt --no-recovery --no-mcp --open "$files/build-mount.mitcad"
ui_expect_log 'mounted, 4 hole\(s\), 0 hardware' 'the bracket mounted with its four holes'
case $steps in
timeline-mount-cell)
  ui_expect_log 'Timeline mount Bracket clicked: edit the mount' 'a click on the mount cell edits the mount'
  ui_expect_log 'Mount list shown for Mount Bracket' 'the list of what the mount contains over its cell'
  ui_expect_log 'cancelled: the mount of Bracket is back' 'Cancel in the item panel takes the dissolve back'
  ;;
timeline-mount-sets)
  ui_expect_log 'Timeline mounts of Bracket x5 shown' "the cell's arrow shows each mount"
  ui_expect_log 'Took Bracket \(2\) out of its set' 'one mount of five taken out'
  ui_expect_log 'Separated the mount of Bracket x5 into features' 'all five separated into features'
  ui_expect_log 'Removed the mount of Bracket x5' 'all five deleted, their components kept'
  ;;
timeline-mount-series)
  ui_expect_log 'joined to the mounts of C2' 'Shift + click on Mount joins the next one'
  ui_expect_log 'Timeline mount Bracket x3 clicked: show each mount' 'a click on the cell shows each mount'
  ;;
esac
ui_expect_log 'TestDriver: done' "the steps of $steps"
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt $steps"
