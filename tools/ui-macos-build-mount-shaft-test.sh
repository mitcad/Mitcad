#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/MountCard.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/mount_setup.rs core/model-build core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-shaft.mitcad-ui tools/ui-scripts/build-mount-shaft.json
# Mount Component with a round mount face (mitcad#4605) on macOS, through
# the test driver (tools/ui-scripts/build-mount-shaft.mitcad-ui, the same
# script as the Windows test's), with the side-middle test's library of
# one synthetic 20x40 profile made here and fetched from a local git
# repository, and a design of one profile standing, a rod and a block with
# a blind hole: the rod's round face hides the profile's rows and shows the
# shaft's, its ghost follows the pointer into the hole, a click on the
# hole's wall picks it, Mount puts the rod 10 into the hole, the timeline's
# mount cell edits it and lists its joint and the rod.
# Usage: tools/ui-macos-build-mount-shaft-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-shaft}"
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
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-shaft.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount-shaft.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-shaft.mitcad-ui \
  ui_run_app build-mount-shaft --ui=qt --no-recovery --no-mcp --open "$files/build-mount-shaft.mitcad"
ui_expect_log 'a round mount face: a shaft into a hole' "the rod's round face makes a shaft mount"
ui_expect_log 'under the pointer, depth 0' 'the ghost follows the pointer into the hole'
ui_expect_log 'mounted as a shaft, 0 warning\(s\)' 'the rod mounted into the hole'
ui_expect_log 'Timeline mount Rod clicked: edit the mount' 'a click on the mount cell edits the shaft mount'
ui_expect_log 'mounted again as a shaft' 'the shaft mount edited'
ui_expect_log 'Mount list shown for Mount Rod' 'the mount cell lists the joint and the rod'
ui_expect_log 'TestDriver: done' 'a shaft mounted into a hole'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-shaft'
