#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/PatternCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/Command.hpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-build/src/mount.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-array.mitcad-ui tools/ui-scripts/build-mount.json
# A mount copied with an array from the UI (mitcad#4606) on macOS, through
# the test driver (tools/ui-scripts/build-mount-array.mitcad-ui, the same
# script as the Windows test's), on the Mount Component test's design and
# library: Mount Component with Count and Spacing, each copy its own mount
# and timeline cell, the set told in a copy's list, the set edited from a
# copy, a Rectangular Pattern of the mount picked by its cell, and a copy
# that lands on no side refused in words.
# Usage: tools/ui-macos-build-mount-array-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-array}"
UI_TIMEOUT=360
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
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-array.mitcad-ui \
  ui_run_app build-mount-array --ui=qt --no-recovery --no-mcp --open "$files/build-mount.mitcad"
ui_expect_log 'repeated, 3 mount\(s\) in the set of C2' 'Count 3 mounts the bracket and two copies'
ui_expect_log 'is a copy of the repeated set of C2: editing the set' "a copy's cell edits the set"
ui_expect_log 'the set of C2 edited, 4 mount\(s\)' 'Count 4 edits the set'
ui_expect_log 'Timeline mount Bracket clicked: picked for the command' 'the mount cell picked as what is patterned'
ui_expect_log 'Done Rectangular Pattern' 'the Rectangular Pattern of the mount mounted its copies'
ui_expect_log 'lands on no side of a profile' 'a copy that lands on no side is refused in words'
ui_expect_log 'TestDriver: done' 'a mount copied with an array'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-array'
