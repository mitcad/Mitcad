#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/framework/Command.hpp app/framework/CommandSession.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build tools/cli app/framework/KeyPosition.cpp
# A connector's side and slot (mitcad#3654) on macOS, through the test
# driver (tools/ui-scripts/build-connector-side.mitcad-ui, the same script
# as the Linux and Windows tests'), with a library of a synthetic 20x40
# BUILD profile with two slots on each long side and a bracket with a side
# wall on one edge, made here and fetched from a local git repository:
# the bracket by default on the first slot with its wall towards the
# side's middle, Flip and the F key over the view put the wall on the
# other edge and back, Tab steps Slot to slot 2, Each Slot connects one on
# each slot, the Flip command turns the bracket and puts it back.
# Usage: tools/ui-macos-build-connector-side-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-connector-side}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-profiles --name "Test profiles" --license MIT &&
    mkdir -p "$lib/profiles" "$lib/connectors" &&
    "$2" run "$here/ui-scripts/build-connector-side-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad" &&
    "$2" run "$here/ui-scripts/build-connector-side-bracket.json" --save "$lib/connectors/wall-bracket-test.mitcad" &&
    cp "$here/ui-scripts/build-connector-side-library.json" "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test parts' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-connector-side.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-connector-side.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-connector-side.mitcad-ui \
  ui_run_app build-connector-side --ui=qt --no-recovery --no-mcp --open "$files/build-connector-side.mitcad"
ui_expect_log ', slot 1 of 2 slot_x[+]_1, flip off, leans 0,1,0' 'the default: slot 1, the wall towards the middle'
ui_expect_log ', slot 1 of 2 slot_x[+]_1, flip on, leans 0,-1,0' 'Flip: the wall on the other edge'
ui_expect_log 'Connector: F reverses Flip' 'F over the view reverses Flip'
ui_expect_log "Connector: F reverses Flip [(]by the key's position[)]" "a Russian layout's key at F's place reverses Flip"
ui_expect_log 'Connector: Tab steps Slot' 'Tab steps Slot'
ui_expect_log ', flipped, slot 2' 'connected on slot 2, flipped'
ui_expect_log ', flipped, each slot [(]2[)]' 'one connected on each slot'
ui_expect_log 'TestDriver: done' 'Flip and Slot through the Connector panel, the Flip command turns the bracket and puts it back'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-connector-side'
