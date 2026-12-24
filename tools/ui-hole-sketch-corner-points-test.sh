#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/sketch/PointMarkers.cpp
# check-all sources: app/commands/HoleCommands.cpp app/commands/PlaceInputs.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/hole-sketch-corner-points.mitcad-ui tools/ui-scripts/hole-sketch-corner-points.json
# check-all sources: tools/ui-scripts/hole-sketch-corner-points-reported.mitcad-ui tools/cli
# Hole at the corner points of a finished sketch lying on a body face
# (mitcad#5963, cloud report #2301) through the real UI, with Show sketch
# points off (the default): while an input that takes sketch points takes
# the picks, the shown sketches' points are drawn with their markers, line
# end points too, and a click on a corner takes that sketch point, not the
# face under it nor a line ending there.
#   1. The input script tools/ui-scripts/hole-sketch-corner-points.mitcad-ui
#      on the design mitcad-cli makes of
#      tools/ui-scripts/hole-sketch-corner-points.json (a box with a sketch
#      on its top face, a square of construction lines): the corners
#      without markers outside the command, with them in Hole's Place On
#      (By Pick), which takes a corner, and without them again after Esc;
#      From Sketch's Sketch Points takes the four corners and OK adds one
#      Hole of 4 holes. The saved design has one hole on those four points
#      of the sketch.
#   2. The reported design, when the private test files have it
#      (MITCAD_MITCAD_REPORTED, cloud-2301/; never committed; its archive
#      and design found by their content ids, this part skipped without
#      them): the same in a view from below on its first sketch, on the
#      plane of the body's bottom face
#      (tools/ui-scripts/hole-sketch-corner-points-reported.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-sketch-corner-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The designs and the logs, written again by each run.
work=$root/build/ui-hole-sketch-corner-points
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/hole-sketch-corner-points.json" --save "$work/corners.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# run_script <script> <design> <what>: the input script on the design, until
# its driver ends.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the hole corner points driver timed out ($3)"
  wait "$UI_RUNNER" ||
    ui_fail "the hole corner points driver failed ($3): $(grep -E 'TestDriver|^Hole |^Sketch points shown|^Added|^Preview Hole' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'Sketch points shown for the input: on' "the sketch's points drawn while Hole takes them ($3)"
  ui_expect_log 'Hole Place On: 1 sketch point' "Place On takes a corner of the sketch ($3)"
  ui_expect_log 'Hole Sketch Points: 4 sketch points' "Sketch Points takes the four corners ($3)"
  ui_expect_log 'Added 4 hole(s)' "OK adds the 4 holes ($3)"
  ui_expect_log 'TestDriver: done' "the corners picked in Place On and Sketch Points ($3)"
}

# saved_holes <file> <sketch> <what>: one hole on four points of the sketch
# (their ids, not positions) in the saved design.
saved_holes() {
  jq -e --arg s "$2" '[.features[] | select(.type == "hole")]
      | length == 1 and .[0].placement.type == "sketch_points" and .[0].placement.sketch == $s
        and (.[0].placement.points | length == 4 and all(type == "string"))' "$1" > /dev/null ||
    ui_fail "$3: the saved design has not one hole on four points of $2: $(jq -c '[.features[] | select(.type == "hole") | .placement]' "$1")"
  echo "ok   $3: one Hole on four points of $2"
}

echo "--- 1. A sketch on a box's top face"
cp "$work/corners.mitcad" "$work/corners-picked.mitcad"
run_script hole-sketch-corner-points.mitcad-ui "$work/corners-picked.mitcad" "a sketch on a face"
ui_expect_log 'Sketch points shown for the input: off' "the markers hidden again after the command (a sketch on a face)"
saved_holes "$work/corners-picked.mitcad" F2 "a sketch on a face"

echo "--- 2. The reported design"
archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2301/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = c980e56f ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2301)"
else
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
  design=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = b2b9585e ] && { design=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$design" ] || ui_fail 'the reported archive holds no design b2b9585e'
  cp "$design" "$work/reported-picked.mitcad"
  run_script hole-sketch-corner-points-reported.mitcad-ui "$work/reported-picked.mitcad" "the reported design"
  saved_holes "$work/reported-picked.mitcad" F1 "the reported design"
fi
ui_finish 'UI Hole at the corner points of a finished sketch'
