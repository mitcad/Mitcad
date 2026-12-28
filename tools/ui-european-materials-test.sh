#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print/MaterialProperties.cpp app/print/MaterialsDialog.cpp app/print/PrintLibrary.cpp app/commands/MaterialCommands.cpp app/browser/LibraryPicker.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-leaves/src/european_materials.rs core/model-leaves/src/material_dataset.rs core/model-leaves/data/european_materials.json core/model-api/src/materials.rs
# check-all sources: core/model/src/document/library_items.rs core/model-commands/src/document/material_import.rs
# The European grades of the bundled material dataset (mitcad#7235), on a
# private Xvfb display: the test driver's script
# tools/ui-scripts/european-materials.mitcad-ui (shared with the Windows and
# macOS tests; it says what it does: S355J2 found by its number 1.0577 from
# the Materials window's search, the grades of one region alone, S355J2 made
# in the design and found there, the choice remembered, and 1.4301 given to a
# body from the Material tool's picker). A second start in the dark theme
# (MITCAD_TEST_COLOR_SCHEME, european-materials-dark.mitcad-ui) takes the
# dark pictures, which must differ from the light ones. The pictures of the
# list, an entry (light and dark) and the picker stay in
# build/ui-european-materials-pictures (UI_PICTURES).
# Usage: tools/ui-european-materials-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-european-materials.XXXXXX")
PICTURES=${UI_PICTURES:-$ROOT/build/ui-european-materials-pictures}
mkdir -p "$PICTURES"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/grades.mitcad
"$CLI" run "$here/ui-scripts/european-materials.json" --save "$FILE" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
# The user's library in the test's own folder: no materials of the user's.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
export MITCAD_TEST_WORK=$PICTURES
ui_start_display
# run_script NAME: the app on the design with the driver's script NAME, to
# its end.
run_script() {
  # The window may take long on a loaded check machine: the application's
  # start took 22 to 36 s there where 2 s is usual, past the library's 20 s.
  UI_WINDOW_WAIT=180 MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui MITCAD_TEST_STEP_MS=70 \
    ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$FILE"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}
unset MITCAD_TEST_COLOR_SCHEME
run_script european-materials
ui_expect_log 'TestDriver: done' "S355J2 found by its number, and 1.4301 given to a body"
export MITCAD_TEST_COLOR_SCHEME=dark
run_script european-materials-dark
unset MITCAD_TEST_COLOR_SCHEME
ui_expect_log 'Colour scheme in effect: dark' "the second start is in the dark theme"
ui_expect_log 'TestDriver: done' "the dark pictures taken"
for picture in european-s355j2 european-list; do
  cmp -s "$PICTURES/$picture-dark.png" "$PICTURES/$picture-light.png" && {
    ui_fail "$picture-dark.png is the same picture as $picture-light.png"
    exit 1
  }
done
echo "PASS: European material grades (pictures in $PICTURES)"
