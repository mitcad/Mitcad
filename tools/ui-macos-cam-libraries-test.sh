#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp app/cam/CamToolLibraryDialog.cpp
# check-all sources: app/print/LibraryPlaceList.cpp app/commands/CutterChoice.cpp core/model-cam/src/document/cam tools/cli
# The CNC libraries' UI tests (mitcad#7226) in the Qt frontend on macOS: the
# input script tools/ui-scripts/<name>.mitcad-ui that the Linux test
# tools/ui-<name>-test.sh runs (each says what it does), on the design and
# the library mitcad-cli makes: cam-libraries (cam-libraries.json, in a
# project), cam-libraries-no-design (its library, no design open) and
# cutter-choice (cutter-choice.json). Each is registered by
# cmake/ui-tests/macos/ui-macos-<name>.cmake. The pictures stay in the
# output folder.
# Usage: tools/ui-macos-cam-libraries-test.sh <name> <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 4 ]; then
  echo "usage: $0 <name> <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
name=$1
ui_init "$2" "$4"
UI_TIMEOUT=240
work=$UI_OUT/files
# A run before this one left its libraries there.
rm -rf -- "${UI_OUT:?}/files"
project=$work/project
export MITCAD_TEST_WORK=$work MITCAD_CAM_LIBRARY_DIR=$work/cam-library
# No tool libraries of MitCad's own beside the test's.
export MITCAD_DEFAULT_TOOL_LIBRARIES=0
mkdir -p "$project/.mitcad" "$MITCAD_CAM_LIBRARY_DIR"
design=$work/part.mitcad
model=cam-libraries
if [ "$name" = cutter-choice ]; then model=cutter-choice; fi
if [ "$name" = cam-libraries ]; then
  printf '%s\n' '{"format":"mitcad-project","version":1}' > "$project/.mitcad/project.json"
  design=$project/part.mitcad
fi
"$3" run "$here/ui-scripts/$model.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; exit 1; }
arguments=(--ui=qt --no-native-dialogs --no-recovery --no-mcp)
if [ "$name" != cam-libraries-no-design ]; then arguments+=(--open "$design"); fi
MITCAD_TEST_COLOR_SCHEME=light MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/$name.mitcad-ui \
  ui_run_app "$name" "${arguments[@]}"
ui_expect_log '^TestDriver: done' "every step of tools/ui-scripts/$name.mitcad-ui"
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
if [ "$name" = cam-libraries ]; then
  ui_expect_log "An empty cell uses My library's number, else MitCad's[.]" "the project's cutting data says whose numbers count"
fi
if [ "$UI_FAILURES" -gt 0 ]; then ui_log_tail; exit 1; fi
echo "PASS: $name in Qt on macOS (pictures in $work)"
