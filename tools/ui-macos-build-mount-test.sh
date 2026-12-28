#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount.mitcad-ui tools/ui-scripts/build-mount.json
# check-all sources: tools/ui-scripts/build-side-middle-profile.json tools/ui-scripts/build-mount-library.json
# check-all sources: tools/ui-scripts/build-mount-cap-screw.json tools/ui-scripts/build-mount-slot-screw.json
# Mount Component (mitcad#4345, mitcad#4374) on macOS, through the test
# driver (tools/ui-scripts/build-mount.mitcad-ui, the same script as the
# Linux and Windows tests'), with a library of the side-middle test's
# synthetic 20x40 profile, a cap screw and a slot screw made here and
# fetched from a local git repository, and a design of one profile standing and a bracket with its
# mount setup beside it: a click on the bracket hides its setup picks, a
# click on the profile's side previews four drilled M5 clearance holes,
# Mount puts the bracket on the side and cuts the holes into the profile,
# one undo takes it back.
# Usage: tools/ui-macos-build-mount-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$lib/profiles" "$lib/fasteners" &&
    "$2" run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" &&
    "$2" run "$here/ui-scripts/build-mount-cap-screw.json" --save "$lib/fasteners/cap-screw-test.mitcad" &&
    "$2" run "$here/ui-scripts/build-mount-slot-screw.json" --save "$lib/fasteners/slot-screw-test.mitcad" &&
    cp "$here/ui-scripts/build-mount-library.json" "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test parts' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount.mitcad-ui \
  ui_run_app build-mount --ui=qt --no-recovery --no-mcp --open "$files/build-mount.mitcad"
ui_expect_log 'has its mount setup' 'a bracket with its mount setup needs no setup picks'
ui_expect_log 'drill M5, drill M5, drill M5, drill M5' 'the preview lists four drilled M5 clearance holes'
ui_expect_log 'mounted, 4 hole\(s\), 0 hardware' 'the bracket mounted with its four holes'
ui_expect_log 'TestDriver: done' 'a bracket mounted on a profile side'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount'
