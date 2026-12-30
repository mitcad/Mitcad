#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/Connections.cpp app/library/PartPicker.cpp
# check-all sources: app/framework/TestDriver.cpp core/model-build tools/cli tools/ui-build-connections-fixture.sh
# Profiles joined as they are placed, and joined another way afterwards
# (mitcad#7472), on macOS, through the test driver
# (tools/ui-scripts/build-connections.mitcad-ui, the same script as the
# Linux and Windows tests'), with a library of a synthetic profile, a screw,
# a plate and two connections made here and fetched from a local git
# repository: a crossbar placed between two posts with a connection at both
# ends, changed at both junctions in Connector, and the ends' codes in the
# Cut List.
# Usage: tools/ui-macos-build-connections-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
. "$here/ui-build-connections-fixture.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-build-connections}"
UI_TIMEOUT=300
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
make_build_connections_fixture "$2" "$here/ui-scripts" "$files" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/build-connections.mitcad-ui \
  ui_run_app build-connections --ui=qt --no-recovery --no-mcp --open "$files/build-connections.mitcad"
ui_expect_log 'Placed with 2 connection[(]s[)]' 'a crossbar placed with a connection at both ends'
ui_expect_log ', at 2 junctions, in place of the one there' 'both junctions joined another way at once'
ui_expect_log ', codes A M5, B M5' "the cut list has the codes of the crossbar's ends"
ui_expect_log 'TestDriver: done' 'profiles joined while placing, in Connector and in the Cut List'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt build-connections'
