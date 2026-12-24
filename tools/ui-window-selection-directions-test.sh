#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/window-selection-directions.mitcad-ui
# check-all sources: tools/ui-scripts/window-selection-directions.json app/framework/TestDriverOrbitCenter.cpp tools/cli
# What a window in the 3D view takes, dragged in all four diagonal
# directions (mitcad#6111), through the real UI: the input script
# tools/ui-scripts/window-selection-directions.mitcad-ui on four bodies
# mitcad-cli makes of window-selection-directions.json, one wholly inside
# the window, one it crosses, two outside. From left to right the body
# inside alone, from right to left the crossed one too, up or down, checked
# by name: with the default filters, with Only Bodies and in a command's
# input. Then a click right behind a window to the left, before the frame
# that applies it (mitcad#6244): the window keeps the body it crosses.
# The windows of sketch mode: tools/ui-sketch-window-crossing-test.sh.
# The design stays in build/ui-window-selection-directions, overwritten by
# the next run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-window-selection-directions-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$ROOT/build/ui-window-selection-directions
mkdir -p "$WORK"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$WORK"
FILE=$WORK/directions.mitcad
trap ui_cleanup EXIT

"$CLI" run "$HERE/ui-scripts/window-selection-directions.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
export MITCAD_TEST_INPUT=$HERE/ui-scripts/window-selection-directions.mitcad-ui
ui_start_app --open "$FILE"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the input script timed out"
# On a failure the log's end, so that what a window selected instead shows.
wait "$UI_RUNNER" || { tail -n 120 "$UI_LOG" >&2; ui_fail "the input script failed"; }
UI_RUNNER=""
ui_expect_log "TestDriver: done" "every window took what its horizontal direction says"

ui_finish "window selection directions"
