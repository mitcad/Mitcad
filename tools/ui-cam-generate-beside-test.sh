#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ViewWait.cpp app/framework/ViewWait.hpp app/MainWindowJobs.cpp app/cam/MainWindowCam.cpp
# check-all sources: tools/ui-scripts/cam-generate-beside.json tools/ui-scripts/cam-slope.json
# check-all sources: tools/ui-scripts/cam-generate-beside-close.mitcad-ui
# Generate beside the toolpath (app/framework/ViewWait.hpp) through the real
# UI: a Generate of several seconds shows no dialog but a card beside the
# operation's row. Meanwhile the view turns and zooms; a click, a key, a
# shortcut and a context menu do nothing; the card's Cancel, and Esc the
# next time, stop the job and the operation stays not generated. Parameters,
# a window of its own, waits as the main window does. Exit meanwhile cancels
# the job and quits.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-generate-beside-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-generate-beside.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-slope.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the block"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-generate-beside.json" --open "$WORK/block.mitcad" \
  --save "$WORK/fine.mitcad" > "$WORK/cli-fine.log" 2>&1 ||
  { cat "$WORK/cli-fine.log"; ui_fail "mitcad-cli: the fine finishing"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/fine.mitcad"
ui_expect_log 'Browser CAM: Setup 1 [Saved roughing not_generated, Fine finishing not_generated]' "the design is open"
ui_sync

# The place of the card's Cancel.
cancel_place() {
  sed -n 's/^Progress card at .*, its Cancel at \([0-9]*\),\([0-9]*\)$/\1 \2/p' "$UI_LOG" | tail -1 |
    { read -r cx cy && echo $((X + cx * UI_SCALE)) $((Y + cy * UI_SCALE)); }
}

ui_mark
ui_command "Generate"
ui_expect_new 'Progress card shown: ' "Generate shows the card"
ui_expect_new ', its Cancel at ' "beside a row"
xdotool search --onlyvisible --name '^Computing$' > /dev/null 2>&1 && ui_fail "Generate shows the progress dialog too"

# The view pans, turns and zooms.
ui_view_drag 2 55 55 60 50
ui_expect_new 'View navigation timing: pan' "the view pans while Generate runs"
xdotool keydown shift
ui_view_drag 2 55 55 65 45
xdotool keyup shift
ui_expect_new 'Camera direction ' "the view turns while Generate runs"
xdotool mousemove $(ui_view_at 55 55) click --repeat 3 4
ui_expect_new 'View navigation timing: wheel' "the view zooms while Generate runs"

# Nothing else is taken.
ui_mark
ui_view_click 55 55
ui_view_click 60 55 3
ui_key Delete
ui_key s
ui_key ctrl+z
sleep 0.5
ui_busy || ui_fail "Generate ended before the test was through"
ui_expect_none -E '^Command search opened|^Context menu|^Undid|cancel requested' "clicks and keys do nothing meanwhile"

[ -n "${UI_PICTURES:-}" ] && import -window root "$UI_PICTURES/generate-beside.png"
xdotool mousemove $(cancel_place) click 1
ui_expect_new 'cancel requested after ' "the card's Cancel asks the job to stop"
ui_expect_new ' cancelled after ' "the job stops"
ui_sync

ui_mark
ui_command "Generate"
ui_expect_new ', its Cancel at ' "the card again"
ui_key Escape
ui_expect_new ' cancelled after ' "Esc stops the job"
ui_sync

# The design's other windows wait too: Parameters, open beside the view, takes
# no click and no key while the card shows, and Esc there stops the job.
# (No ui_sync meanwhile: its key is dropped as every other.)
ui_mark
ui_command "Edit Parameters"
ui_expect_new 'Parameters dialog opened' "Parameters is open"
ui_expect_new 'Parameters search at ' "its search field"
ui_focus_dialog '^Parameters( |$)'
parameters=$(xdotool search --onlyvisible --name '^Parameters( |$)' 2> /dev/null | head -1)
ui_focus_main
ui_mark
ui_command "Generate"
ui_expect_new ', its Cancel at ' "the card with Parameters open"
ui_mark
xdotool windowfocus --sync "$parameters"
ui_click_logged "Parameters search"
xdotool type --delay 40 "zz"
ui_click_logged "Parameters add parameter"
sleep 0.5
ui_busy || ui_fail "Generate ended before Parameters was tried"
ui_expect_none -E '^Parameters (search "|add user parameter)|^Input dropped|cancel requested' "Parameters takes nothing meanwhile"
ui_key Escape
ui_expect_new 'cancel requested after ' "Esc in Parameters asks the job to stop"
ui_expect_new ' cancelled after ' "and the job stops"
ui_focus_dialog '^Parameters( |$)'
ui_click_logged "Parameters search"
xdotool type --delay 40 "zz"
ui_expect_new 'Parameters search "zz"' "Parameters takes clicks and keys again"
ui_sync
ui_click_logged "Parameters OK"
ui_focus_main

# The window takes everything again.
ui_mark
ui_key s
ui_expect_new 'Command search opened' "the window takes keys again"
ui_key Escape

# Exit while the card shows: the job is cancelled, then MitCad quits.
ui_stop_app
MITCAD_TEST_INPUT=$here/ui-scripts/cam-generate-beside-close.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --open "$WORK/fine.mitcad"
expect_exit "Exit during Generate cancels it and quits" 60
grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail "a failed driver step"
ui_expect_log 'Close while computing: cancelling' "Exit asks the job to stop"
ui_finish "UI CAM Generate beside the toolpath: the view stays free, Cancel and Esc stop it"
