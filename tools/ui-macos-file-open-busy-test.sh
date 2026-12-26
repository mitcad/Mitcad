#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileOpenFilter.cpp app/files/FileOpenFilter.hpp app/framework/DeliveryWait.cpp
# check-all sources: app/framework/BusyTurns.cpp app/framework/OpenSteps.hpp app/framework/ModelBusyDrop.hpp
# check-all sources: app/WindowManager.cpp app/cloud/CloudLinks.cpp app/main.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/file-open-busy.mitcad-ui
# A file and a link the system sends while a design opens wait for it
# (mitcad#6763, GitHub mitcad/Mitcad#1943: MitCad ended on macOS): the shared
# steps tools/ui-scripts/file-open-busy.mitcad-ui, as
# tools/ui-file-open-busy-test.sh runs them on Linux. The second file comes
# in a turn of the event loop inside the first one's open every time; real
# requests of the system are ui-macos-document-open-test.sh's.
# Usage: bash tools/ui-macos-file-open-busy-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-file-open-busy}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_BUSY_TURN_MS=0
mkdir -p "$MITCAD_TEST_WORK"
box() {
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' "$2" "$3" "$4" > "$MITCAD_TEST_WORK/$1.json"
  "$cli" run "$MITCAD_TEST_WORK/$1.json" --save "$MITCAD_TEST_WORK/$1.mitcad" >> "$UI_OUT/setup.log" 2>&1 ||
    { cat "$UI_OUT/setup.log" >&2; exit 1; }
}
box first 10 20 30
box second 4 5 6
UI_TIMEOUT=150
MITCAD_TEST_INPUT=$here/ui-scripts/file-open-busy.mitcad-ui \
  ui_run_app file-open-busy --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log 'TestDriver: done' 'every step ran'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
first_at=$(grep -n '^Opened .*/first[.]mitcad$' "$UI_LOG_FILE" | head -1 | cut -d: -f1)
second_at=$(grep -n '^Opened .*/second[.]mitcad$' "$UI_LOG_FILE" | head -1 | cut -d: -f1)
link_at=$(grep -n '^Cloud link from system: ' "$UI_LOG_FILE" | head -1 | cut -d: -f1)
if [ -n "$first_at" ] && [ -n "$second_at" ] && [ -n "$link_at" ] && [ "$first_at" -lt "$second_at" ] &&
  [ "$second_at" -lt "$link_at" ]; then
  ui_pass 'the designs and the link opened in the order they came'
else
  ui_fail 'the designs and the link did not open in the order they came'
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: files opened while a design opens; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: files opened while a design opens; evidence in $UI_OUT"
