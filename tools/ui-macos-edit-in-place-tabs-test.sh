#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp app/MainWindow.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/WindowManager.cpp app/framework/TitleBar.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/TestDriverDocumentWindows.cpp tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-tabs.mitcad-ui tools/ui-scripts/edit-in-place-windows.mitcad-ui
# check-all sources: tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# The document tabs while a design is lent to Edit in Place (mitcad#3411,
# mitcad#3463) on macOS, through the test driver, as
# tools/ui-edit-in-place-tabs-test.sh on Linux: the shared steps
# tools/ui-scripts/edit-in-place-tabs.mitcad-ui click the lent part's own
# tab, the holder's tab, the lent notice's Show holder.mitcad and both tabs'
# × (Continue Editing) at the places the tabs log by index, in the Floating
# and the Docked layout, each at 1280 x 800 and at 900 x 700; then
# edit-in-place-windows.mitcad-ui with the designs in windows of their own
# (Floating). The lent design's commands and keys stay unavailable, and
# Finish with Discard gives the part back.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-edit-in-place-tabs-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-edit-in-place-tabs}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
work=$UI_OUT/files

# run <script> <chrome> <width> <height>: the shared steps on fresh files,
# the app started on the holder in that layout and that window size.
run() {
  local name="$1 $2 $3x$4"
  echo "--- $name"
  rm -rf "$work"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the part ($name)"
    return
  }
  # The holder made in the part's folder: the link is part.mitcad.
  (cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") \
    > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the holder ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui \
    MITCAD_TEST_WINDOW_WIDTH=$3 MITCAD_TEST_WINDOW_HEIGHT=$4 MITCAD_TEST_RUN=$2-$3 \
    ui_run_app "$1-$2-$3" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$2" \
    --open "$work/holder.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^TestDriver: quit' "the lent design's tabs, Show and × with the mouse ($name)"
  ui_expect_log '^Finish Edit in Place C[0-9]*: ' "Finish ended the mode ($name)"
}

run edit-in-place-tabs floating 1280 800
run edit-in-place-tabs floating 900 700
run edit-in-place-tabs docked 1280 800
run edit-in-place-tabs docked 900 700
run edit-in-place-windows floating 1280 800
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Edit in Place: the lent design keeps its tabs clickable'
