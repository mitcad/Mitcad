#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildPipingCommand.cpp app/cloud/PipingLibraries.cpp app/framework/CommandSession.cpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-scripts/piping
# Piping (mitcad#7161) on macOS, through the test driver
# (tools/ui-scripts/build-piping.mitcad-ui, the same script as the Linux and
# Windows tests'), with the test library of tools/ui-scripts/piping made
# here: the group shown once a subscribers' library is on the computer, the
# choices narrowing, a line by clicked ends, a pipe to an end, a flange set
# with a weld seam, an edit and Undo.
# Usage: tools/ui-macos-build-piping-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
. "$here/ui-piping-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-piping}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
piping_design "$2" "$here/ui-scripts" "$files" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
# The application's own library cache: empty.
export MITCAD_LIBRARIES_DIR=$files/cache
export MITCAD_TEST_FINE=alt
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-piping.mitcad-ui \
  ui_run_app build-piping --ui=qt --no-recovery --no-mcp --open "$files/build-piping.mitcad"
ui_expect_log 'Piping: shown' 'the group comes with the library'
ui_expect_log '0 library design[(]s[)] read' "the panel opens without a library's design"
ui_expect_log 'length 568.000 to an end' 'a pipe as long as it is to the end picked'
ui_expect_log 'Piping flange set: gasket, flange, bolt' 'a flange with what goes with it'
ui_expect_log 'TestDriver: done' 'a line of pipes, a flange set, an edit and Undo'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-piping'
