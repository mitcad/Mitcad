#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/commands/HoleChoices.hpp app/commands/PlaceInputs.cpp
# check-all sources: app/framework/CommandSession.cpp core/model-api/src/hole_sketch.rs core/model/src/features/hole.rs
# check-all sources: tools/ui-scripts/hole-placement-sketch.mitcad-ui tools/ui-scripts/hole-placement-sketch.json tools/cli
# check-all sources: app/framework/CommandSessionHover.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/CommandSessionHold.cpp
# Several holes by clicks on one face, kept as a placement sketch
# (mitcad#4777, GitHub mitcad/Mitcad#1639) through the real UI, in the
# Floating and the Docked layout: the input script
# tools/ui-scripts/hole-placement-sketch.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/hole-placement-sketch.json (a 60 x 40 x 20
# box). Hole, a click and three Ctrl + clicks on the box's top face, one
# taken out and added again by Ctrl + click; every hole shows its two
# distances in the view, and the first hole's 15 mm typed as 20 in its
# value box moves it alone; Ctrl held over the front face shows the
# marker in the error colour with the reason, and a Ctrl + click there
# keeps the 4 holes (mitcad#4873); OK: one Hole of 4 holes, one undo step,
# whose edit panel counts the 4 holes of its sketch (mitcad#4873), which
# Undo takes back with its sketch; Cancel leaves nothing; a plain click
# after a Ctrl + click places one hole again, and a Shift + click adds
# the last hole and OK at once. The design saved after the OK has one
# hole on every point of its sketch (`sketch_points` with `all`) and that
# sketch on the top face with the 4 points where they were clicked (the
# first where its distance was typed), each with its two distances
# (point_line_distance dimensions to the edges projected into it).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-placement-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The designs and the logs, written again by each run.
work=$root/build/ui-hole-placement-sketch${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/hole-placement-sketch.mitcad-ui
"$cli" run "$here/ui-scripts/hole-placement-sketch.json" --save "$work/holes.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display

# saved_design <file> <layout>: the hole and its placement sketch as the
# design file has them after the OK.
saved_design() {
  local file=$1 layout=$2 sketch
  sketch=$(jq -r '[.features[] | select(.type == "hole")] | if length == 1 then .[0].placement.sketch // "" else "" end' "$file")
  [ -n "$sketch" ] || ui_fail "$layout: the saved design has not one hole on a sketch: $(jq -c '[.features[] | select(.type == "hole") | .placement]' "$file")"
  jq -e --arg s "$sketch" '[.features[] | select(.type == "hole")][0].placement == {"type": "sketch_points", "sketch": $s, "all": true}' \
    "$file" > /dev/null ||
    ui_fail "$layout: the hole is not on every point of its sketch: $(jq -c '[.features[] | select(.type == "hole")][0].placement' "$file")"
  echo "ok   $layout: one Hole on every point of its placement sketch $sketch"
  jq -e --arg s "$sketch" '.features[] | select(.uid == $s) | .type == "sketch" and (.plane.face == "F1:top")' "$file" > /dev/null ||
    ui_fail "$layout: the placement sketch is not on the top face: $(jq -c --arg s "$sketch" '.features[] | select(.uid == $s) | .plane' "$file")"
  # Its own points (no projected or construction ones): the four clicked,
  # within 1 mm of where the clicks were (the face sketch's x and y are the
  # design's), the first at the distance typed for it (20 mm from the left
  # edge, mitcad#4873).
  jq -e --arg s "$sketch" '
    [.features[] | select(.uid == $s) | .entities[]
      | select(.type == "point" and ((.reference // false) | not) and ((.construction // false) | not)) | .at] as $p
    | ($p | length) == 4 and
      ([[20, 10], [45, 10], [45, 30], [15, 30]]
       | all(. as $w | $p | any(((.[0] - $w[0]) * (.[0] - $w[0]) < 1) and ((.[1] - $w[1]) * (.[1] - $w[1]) < 1))))' \
    "$file" > /dev/null ||
    ui_fail "$layout: the sketch's points are not the four clicked: $(jq -c --arg s "$sketch" '[.features[] | select(.uid == $s) | .entities[] | select(.type == "point")]' "$file")"
  echo "ok   $layout: the sketch's 4 points where they were clicked"
  jq -e --arg s "$sketch" '[.features[] | select(.uid == $s) | .dimensions[] | select(.type == "point_line_distance" and ((.driven // false) | not))] | length == 8' \
    "$file" > /dev/null ||
    ui_fail "$layout: the sketch has not two driving distances per point: $(jq -c --arg s "$sketch" '[.features[] | select(.uid == $s) | .dimensions[]]' "$file")"
  echo "ok   $layout: each point with its two distances to the projected edges"
}

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/holes.mitcad" "$work/holes-$1.mitcad"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$work/holes-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the hole placement sketch driver timed out ($1)"
  wait "$UI_RUNNER" ||
    ui_fail "the hole placement sketch driver failed ($1): $(grep -E 'TestDriver|^Hole Place On|^Added|^Preview Hole' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'Hole Place On: Ctrl+click adds a hole, 4 hole(s)' "a click and three Ctrl + clicks: 4 holes ($1)"
  ui_expect_log 'Hole Place On: Ctrl+click takes out hole 2, 3 hole(s)' "a Ctrl + click on a hole takes it out ($1)"
  ui_expect_log 'Hole Place On: hole 1 at distances' "a hole placed before the last moved by its distance in the view ($1)"
  ui_expect_log 'Not here: further holes go on the same face provisional refused (at)' \
    "Ctrl over another face: the marker in the error colour with the reason ($1)"
  ui_expect_log 'Hole Place On: Ctrl+click off the face of the holes, 4 hole(s) kept' \
    "a Ctrl + click on another face keeps the holes ($1)"
  ui_expect_log 'Hole placement kept: every point of' "the edit panel counts the holes of the sketch ($1)"
  ui_expect_log 'Added 4 hole(s)' "OK adds the 4 holes ($1)"
  ui_expect_log 'Hole Place On: a click places one hole' "a plain click places one hole again ($1)"
  ui_expect_log 'Added 3 hole(s)' "a Shift + click adds the last hole and OK at once ($1)"
  ui_expect_log 'TestDriver: done' "the holes, Undo, Cancel and Shift + click ($1)"
  saved_design "$work/holes-$1.mitcad" "$1"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Hole placement sketch'
