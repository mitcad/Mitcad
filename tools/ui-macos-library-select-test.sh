#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/library/PartPicker.cpp
# check-all sources: app/library/SelectedDetails.cpp app/library/TilePictures.cpp app/framework/BackgroundCheck.hpp
# check-all sources: app/commands/MountCommands.cpp app/library/PlacingOptions.cpp core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/library-select.mitcad-ui tools/ui-scripts/library-select.py
# The component selected in Insert from Library, read by itself after the
# tiles (mitcad#7269), on macOS: the steps of the Linux test
# (tools/ui-library-select-test.sh) on the same library, and the same check
# of the log.
# Usage: tools/ui-macos-library-select-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-library-select}"
UI_TIMEOUT=240
# A folder of this run's own: an earlier run's library is not used again.
mkdir -p "$UI_OUT"
files=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 1
export MITCAD_LIBRARIES_DIR=$files/cache MITCAD_TEST_WORK=$files
python3 -I "$here/ui-scripts/library-select.py" make "$2" "$files" "$MITCAD_LIBRARIES_DIR" || exit 1
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/library-select.mitcad-ui \
  ui_run_app library-select --ui=qt --no-recovery --no-mcp --open "$files/empty.mitcad"
ui_expect_log 'TestDriver: done' 'every step of the selection passed'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
python3 -I "$here/ui-scripts/library-select.py" check "$UI_LOG_FILE" || exit 1
echo 'PASS: Qt Insert from Library: the component selected'
