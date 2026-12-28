#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/ReplaceComponentDialog.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp
# check-all sources: app/view/PickFaceGlide.cpp app/framework/CommandSession.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-tools.mitcad-ui tools/ui-scripts/build-mount-tools.json
# check-all sources: tools/ui-scripts/build-mount-tools-bracket.json
# Mount Component's tools (mitcad#4374) on macOS, through the test driver
# (tools/ui-scripts/build-mount-tools.mitcad-ui, the same script as the
# Linux and Windows tests'), with a test library made here (the side-middle
# test's synthetic 20x40 profile and a bracket with its mount setup) and
# fetched from a local git repository: Source From Library... inserts the
# bracket and it is mounted; a mount out of date is marked in the Browser
# and the timeline and Bring the Holes Along fixes it; Replace Component
# with a plate without a mount setup opens Mount Setup, which replaces; the
# view goes to the plate for its mount face and back (mitcad#7326).
# Usage: tools/ui-macos-build-mount-tools-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-tools}"
UI_TIMEOUT=420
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
    "$2" run "$here/ui-scripts/build-mount-tools-bracket.json" --save "$files/bracket.mitcad" &&
    "$2" library add "$lib" "$files/bracket.mitcad" --id bracket --name Bracket --designation Bracket \
      --category brackets &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test parts' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-tools.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount-tools.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-tools.mitcad-ui \
  ui_run_app build-mount-tools --ui=qt --no-recovery --no-mcp --open "$files/build-mount-tools.mitcad"
ui_expect_log 'Mount Component: library part bracket inserted as ' 'From Library inserts the bracket as a copy'
ui_expect_log 'mounted, 4 hole\(s\), 0 hardware' 'the library bracket mounted with its four holes'
ui_expect_log 'Browser holes out of date Root/' 'the Browser marks the mount out of date'
ui_expect_log 'Timeline holes out of date: ' 'the timeline marks its points and holes'
ui_expect_log 'Bring the Holes Along of ' 'Bring the Holes Along brings them along'
ui_expect_log 'Command Mount Setup started' 'Replace with a plate without a setup opens Mount Setup'
ui_expect_log 'set up with 4 hole\(s\) and replaced' 'Mount Setup sets the plate up and replaces'
ui_expect_log 'TestDriver: done' 'the Source row, Bring the Holes Along and Mount Setup'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-tools'
