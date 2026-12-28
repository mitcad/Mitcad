#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp
# check-all sources: app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp
# check-all sources: app/view/PickFaceGlide.cpp app/framework/CommandSession.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-setup.mitcad-ui tools/ui-scripts/build-mount-setup.json
# Mount Component of a component without its mount setup (mitcad#4533) on
# macOS, through the test driver (tools/ui-scripts/build-mount-setup.mitcad-ui,
# the same script as the Windows test's), with the side-middle test's
# library of one synthetic 20x40 profile made here and fetched from a local
# git repository, and a design of one profile standing and a plate with
# four holes and no mount setup beside it: the face pick picks its four
# holes, the side pick previews them before the setup is made, Mount sets
# the plate up and mounts it with its frames hidden and closes the panel,
# one undo takes it back. The view goes to the plate's largest face for the
# mount face, and back after the pick, after Esc and after the user's own
# orbit (mitcad#7326).
# Usage: tools/ui-macos-build-mount-setup-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-setup}"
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
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-setup.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount-setup.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-setup.mitcad-ui \
  ui_run_app build-mount-setup --ui=qt --no-recovery --no-mcp --open "$files/build-mount-setup.mitcad"
ui_expect_log 'needs its mount setup' 'a plate without its mount setup asks for its setup picks'
ui_expect_log 'the view for the mount face: 45\.0 degrees to its face' 'the view goes to the plate for its mount face'
ui_expect_log 'the view goes back to where it was' 'the view goes back after the face'
ui_expect_log 'mount face picked, 4 hole\(s\) of its most common size' 'the face pick picks its four holes'
ui_expect_log 'drill M5, drill M5, drill M5, drill M5' 'the preview lists four drilled M5 holes before the setup'
ui_expect_log 'mounted, 4 hole\(s\), 0 hardware' 'the plate set up and mounted with its four holes'
ui_expect_log 'TestDriver: done' 'a plate without its setup mounted on a profile side'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-setup'
