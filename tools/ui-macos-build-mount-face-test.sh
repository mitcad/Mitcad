#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/commands/PlaceInputs.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model-build/src/mount.rs
# check-all sources: core/model-build/src/mount_face.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-face.mitcad-ui tools/ui-scripts/build-mount-face.json
# check-all sources: tools/ui-scripts/build-mount-face-base.json
# Mount Component on a flat face of any body (mitcad#6892) on macOS, through
# the test driver (tools/ui-scripts/build-mount-face.mitcad-ui, the same
# script as the Linux and Windows tests'), on a design and a linked plate
# made here with mitcad-cli: the edges, the middle and the holes that are
# there, a hole past the edge that turns Mount off, an edit and Undo, Holes
# In and a linked plate machined in the assembly.
# Usage: tools/ui-macos-build-mount-face-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-mount-face}"
UI_TIMEOUT=240
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
setup() {
  "$2" run "$here/ui-scripts/build-mount-face-base.json" --save "$files/base.mitcad" &&
    sed "s|BASE_FILE|$files/base.mitcad|g" "$here/ui-scripts/build-mount-face.json" > "$files/design.json" &&
    "$2" run "$files/design.json" --save "$files/build-mount-face.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-mount-face.mitcad-ui \
  ui_run_app build-mount-face --ui=qt --no-recovery --no-mcp --open "$files/build-mount-face.mitcad"
ui_expect_log 'on a flat face, measured from edges' 'a click on a face is measured from its edges'
ui_expect_log 'on a flat face, measured from middle' 'the middle of the face snapped to'
ui_expect_log 'on a flat face, measured from existing' 'the holes that are there snapped to'
ui_expect_log 'mounted, 4 hole\(s\), 0 hardware' 'the bracket mounted with its four holes'
ui_expect_log 'TestDriver: done' 'Mount Component on a flat face'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-mount-face'
