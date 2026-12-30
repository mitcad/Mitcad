#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamPlayer.cpp app/cam/CamPlayerDock.cpp app/cam/MainWindowCam.cpp
# check-all sources: app/cam/MainWindowCamStock.cpp app/MainWindow.cpp app/MainWindowDocks.cpp app/MainWindowStart.cpp
# check-all sources: tools/ui-scripts/cam-simulate-replaced.mitcad-ui tools/ui-scripts/cam-bar-only.json
# check-all sources: tools/ui-scripts/cam-mill-turn.json tools/ui-scripts/cam-simulate-replaced.json
# Simulate belongs to its design (mitcad#4343, GitHub mitcad/Mitcad#1502),
# the input script tools/ui-scripts/cam-simulate-replaced.mitcad-ui with
# Open in the current window on: the player of a lathe setup (the bar
# alone, tools/ui-scripts/cam-bar-only.json) closed and emptied when
# another design is opened into the window, a mill-turn setup's Simulate
# window (tools/ui-scripts/cam-mill-turn.json with the setup and operations
# of tools/ui-scripts/cam-simulate-replaced.json) closed when the first
# design is opened again from its file, and the player gone with a design
# closed to the Start page, the next design opened from the page without
# it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-simulate-replaced-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-simulate-replaced.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-simulate-replaced.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-bar-only.json" --save "$WORK/cam-bar-only.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-mill-turn.json" --save "$WORK/block.mitcad" >> "$WORK/cli.log" 2>&1 &&
  "$CLI" run "$here/ui-scripts/cam-simulate-replaced.json" --open "$WORK/block.mitcad" \
    --save "$WORK/cam-mill-turn.mitcad" >> "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_open_in_current_window
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-bar-only.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM simulate replaced driver timed out"; exit 1; }
wait "$UI_RUNNER" || { ui_keep_log; cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'CAM simulate dropped with its design: player' "the player closed with its design"
ui_expect_log 'CAM simulate dropped with its design: Simulate window' "Simulate's window closed with its design"
ui_expect_log 'TestDriver: done' "the player and Simulate's window closed as their designs went"
ui_finish "UI CAM Simulate replaced: the player and Simulate's window go with their design"
