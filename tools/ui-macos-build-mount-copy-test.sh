#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/build/BuildModel.cpp app/build/BuildCatalog.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/Command.hpp
# check-all sources: app/MainWindow.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-build core/model-api/src/build.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/build-mount-copy.mitcad-ui tools/ui-scripts/build-mount-copy.json
# check-all sources: tools/ui-scripts/build-mount-copy-screw.json
# A reopened Mount Component copied to another profile with Shift + click
# on Mount (mitcad#7314) on macOS, through the test driver (tools/ui-
# scripts/build-mount-copy.mitcad-ui, the same script as the Linux and
# Windows tests'), on the same design and library: a mount opened by its
# hole, joint, component and Timeline cell, a bracket and a set of three
# copied to the second profile, the source as it was. In the Docked layout,
# then in the Floating one.
# Usage: tools/ui-macos-build-mount-copy-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-copy}"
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
    "$2" run "$here/ui-scripts/build-mount-copy-screw.json" --save "$files/screw.mitcad" &&
    "$2" library add "$lib" "$files/screw.mitcad" --id test-screw --name "Test screw" \
      --designation "Test screw" --category screws &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test parts' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-copy.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount-copy.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
# Mount's tooltips have the keys' signs on macOS (mitcad#7257).
sed -e 's/(Enter; Shift-click: /(↩; ⇧-click: /' "$here/ui-scripts/build-mount-copy.mitcad-ui" \
  > "$files/build-mount-copy.mitcad-ui"
for layout in docked floating; do
  cp "$files/build-mount-copy.mitcad" "$files/build-mount-copy-$layout.mitcad"
  MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$files/build-mount-copy.mitcad-ui \
    ui_run_app "build-mount-copy-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$files/build-mount-copy-$layout.mitcad"
  ui_expect_log 'Panel Mount Component OK Shift-clicked' "Shift + click on Mount in the edit was taken ($layout)"
  ui_expect_log 'next, 1 along the side' "a bracket's copy asked for its side ($layout)"
  ui_expect_log 'next, 3 along the side' "a set's copy asked for its side ($layout)"
  ui_expect_log 'TestDriver: done' "a bracket and a set of three copied to a second profile ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-copy'
