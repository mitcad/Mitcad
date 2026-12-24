#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/commands/CommandSupport.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/hole.rs tools/cli
# check-all sources: tools/ui-scripts/hole-start-object.mitcad-ui tools/ui-scripts/hole-start-object.json
# Hole From Sketch started on a picked face (mitcad#6134, cloud report
# #2348) through the real UI: one sketch on XY with points under two boxes
# of different heights. The input script
# tools/ui-scripts/hole-start-object.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/hole-start-object.json picks the two points
# under each box, Start Object and the box's top face, one Hole per box,
# and opens the first again. The saved design has two holes on the
# sketch's points, each started on its box's top face and cutting that box.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-start-object-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the logs, written again by each run.
work=$root/build/ui-hole-start-object
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hole-start-object.mitcad-ui
"$cli" run "$here/ui-scripts/hole-start-object.json" --save "$work/two-boxes.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/two-boxes.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the hole start object driver timed out"
wait "$UI_RUNNER" ||
  ui_fail "the hole start object driver failed: $(grep -E 'TestDriver|^Hole |^Added|^Preview Hole|^Visibility' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "a Hole on each box from one sketch, and the first opened again"

# Each hole on its two points of the sketch, started on its box's top face
# and cutting that box.
jq -e '[.features[] | select(.type == "hole") | {placement, participants}] == [
    {"placement": {"type": "sketch_points", "sketch": "F3", "points": ["p1", "p2"],
                   "start": {"body": "F1.b0", "face": "F1:top"}}, "participants": ["F1.b0"]},
    {"placement": {"type": "sketch_points", "sketch": "F3", "points": ["p3", "p4"],
                   "start": {"body": "F2.b0", "face": "F2:top"}}, "participants": ["F2.b0"]}]' \
  "$work/two-boxes.mitcad" > /dev/null ||
  ui_fail "the saved holes do not start on their boxes' top faces: $(jq -c '[.features[] | select(.type == "hole") | {placement, participants}]' "$work/two-boxes.mitcad")"
echo "ok   one Hole per box on its two points, started on the box's top face and cutting that box"
ui_finish 'UI Hole started on a picked face'
