#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/forms/ParameterForm.cpp app/library/PlacingOptions.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: tools/cli
# Place Component on the origin's XY plane (mitcad#2868) on macOS, through the test
# driver (tools/ui-scripts/place-on-ground.mitcad-ui, the same script as
# the Linux and Windows tests'), with a library of one synthetic
# configurable bin made here and fetched from a local git repository, in
# an empty design: the card's options form shows every value whole, the
# bin is previewed at the origin before a pick and follows an option's
# change, a click on the origin's XY plane puts it there,
# and Place places it there.
# Usage: tools/ui-macos-place-on-ground-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-place-on-ground}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-ground
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-ground --name "Test ground" --license MIT &&
    "$2" run "$here/ui-scripts/place-on-ground-bin.json" --save "$files/bin.mitcad" &&
    "$2" library add "$lib" "$files/bin.mitcad" --id bin --name Bin --designation Bin --category bins &&
    grep -q '"kind": "foot"' "$lib/mitcad-library.json" &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test design' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    "$2" run "$here/ui-scripts/place-on-ground.json" --save "$files/place-on-ground.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/place-on-ground.mitcad-ui \
  ui_run_app place-on-ground --ui=qt --no-recovery --no-mcp --open "$files/place-on-ground.mitcad"
ui_expect_log 'Place Component Place On: 1 plane \[plane xy\]' "a click on the origin's XY plane picks it"
ui_expect_log 'by its frame foot on ' 'placed on the XY plane'
ui_expect_log 'TestDriver: done' 'the bin previewed, placed on the XY plane and kept as expected'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
