#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp app/MainWindow.hpp app/ViewerVisibility.cpp
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/WindowManager.cpp app/framework/TitleBar.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/TestDriverDocumentWindows.cpp tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-tabs.mitcad-ui tools/ui-scripts/edit-in-place-windows.mitcad-ui
# check-all sources: tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# The document tabs while a design is lent to Edit in Place (mitcad#3411,
# GitHub mitcad/Mitcad#1150) through the real UI, with the mouse: the lent
# part's own tab, the holder's tab, the lent notice's Show holder.mitcad and
# both tabs' × (Continue Editing) in the top bar's row, which the Floating
# and the Docked layout share on Windows and Linux, each at 1280 x 800 and
# at 900 x 700 (tools/ui-scripts/edit-in-place-tabs.mitcad-ui); then the
# designs in windows of their own, Floating
# (tools/ui-scripts/edit-in-place-windows.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-tabs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-edit-in-place-tabs.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
ui_start_display

# run <script> <chrome> <width> <height>: the shared steps on fresh files,
# the app started on the holder in that layout and that window size.
run() {
  local name="$1 $2 $3x$4"
  echo "--- $name"
  "$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli: the part ($name)"; }
  # The holder made in the part's folder: the link is part.mitcad.
  (cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") \
    > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli: the holder ($name)"; }
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  export MITCAD_TEST_WINDOW_WIDTH=$3 MITCAD_TEST_WINDOW_HEIGHT=$4 MITCAD_TEST_RUN=$2-$3
  ui_start_app --ui=qt --no-mcp --no-recovery --chrome="$2" --open "$work/holder.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out ($name)"
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($name)"; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail "a failed driver step ($name)"
  ui_expect_log 'TestDriver: quit' "the lent design's tabs, Show and × with the mouse ($name)"
  grep -q '^Finish Edit in Place C[0-9]*: ' "$UI_LOG" ||
    ui_fail "Finish did not end the mode ($name)"
}

run edit-in-place-tabs floating 1280 800
run edit-in-place-tabs floating 900 700
run edit-in-place-tabs docked 1280 800
run edit-in-place-tabs docked 900 700
run edit-in-place-windows floating 1280 800
ui_finish 'UI Edit in Place: the lent design keeps its tabs clickable'
