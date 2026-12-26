#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/NoticeLevel.cpp core/model/src/drawing core/model-leaves/src/drawing core/model/src/document/drawings.rs
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing.rs core/model-api/src/drawing_review.rs
# check-all sources: app/resources/layout/default.json tools/cli
# Out-of-date whole-assembly views (mitcad#3649, GitHub mitcad/Mitcad#1244)
# through the real UI, on Plate (a 40 x 30 x 5 body, F2.b0) placed twice,
# Plate:1 (O1) and Plate:2 (O2), that mitcad-cli makes with Drawing1:
# Sheet1 a front view of the whole design (1) with a view projected from
# it (2), Sheet2 an isometric view of it (3); then Plate:1 copied 100 mm
# along X (Plate:3, O3), a placement the views do not show:
#   - The drawing opened: both sheet tabs marked out of date, Sheet2's not
#     shown too; view 1 has a marker clear of the rest of the sheet that
#     counts one body not shown, the projected view none; the status bar
#     says it.
#   - A click on the marker selects view 1, its panel says it is out of
#     date and Update from Model takes the keys.
#   - The projected view's panel traces it to view 1 (Select Base View).
#   - Warn When View Is Out of Date cleared: the marker and Sheet1's mark
#     go, one undo step; Ctrl+Z brings them back.
#   - Update from Model: view 1 draws the three plates, Sheet1's tab clear
#     and no marker; Ctrl+Z makes it out of date again.
#   - Include View Warnings (the command search) on and off.
# The exports' markers, gone and repeated placements, exclusions, save and
# reopen, older files and chosen bodies are the model's tests
# (core/model-tests/drawing/src/stale_view_3649_tests.rs).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-stale-views-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d "$HOME/mitcad-ui-drawing-stale-views.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE="$WORK/stale.mitcad"

cat > "$WORK/stale.json" << EOF
[
  {"cmd": "create_component", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "copy_occurrence", "occurrence": "Plate:1", "transform": {"translation": [50, 0, 0]}},
  {"cmd": "add_drawing", "size": "A3"},
  {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front", "at": [120, 180], "scale": "1:1"},
  {"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1, "side": "below"},
  {"cmd": "add_drawing_sheet", "drawing": "D1"},
  {"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base", "direction": "iso", "at": [150, 150], "scale": "1:1"},
  {"cmd": "copy_occurrence", "occurrence": "Plate:1", "transform": {"translation": [100, 0, 0]}}
]
EOF
"$CLI" run "$WORK/stale.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# settled "logged place": waits until the place logged last for it stays
# the same over a sync and a short wait.
settled() {
  local before after
  for _ in $(seq 1 20); do
    before=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    ui_sync
    sleep 0.3
    after=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    [ -n "$after" ] && [ "$before" = "$after" ] && return 0
  done
  ui_fail "the place of '$1' did not settle"
}

# view_draws view bodies why: since the mark, the log's line of the view's
# projection (mitcad#1033) with that many bodies.
view_draws() {
  local pattern="^Drawing projection of view $1: $2 bodies, [0-9]+\.[0-9] ms, (projected exactly|projected from a triangulation|from the cache)\$"
  for _ in $(seq 1 30); do
    if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "$pattern"; then
      echo "ok   view $1 draws $2 bodies: $3"
      return 0
    fi
    ui_sync
    sleep 0.2
  done
  ui_fail "view $1 does not draw $2 bodies ($3): no such line of its projection in the log"
}

# no_marker view why: since the mark, the sheet's places were logged
# again (view 1's) without the view's out-of-date marker.
no_marker() {
  ui_expect_new "Drawing view 1 at " "the sheet's places logged again"
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Drawing view $1 out-of-date marker at "; then
    ui_fail "view $1 still has its out-of-date marker ($2)"
  fi
  echo "ok   no marker on view $1: $2"
}

no_refusal() {
  grep -q "Drawing command refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a drawing command was refused"
  return 0
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "stale.mitcad" "the design opened"
# The three plates' rows do not fit the Browser: it opens folded below the
# root (mitcad#426), the Drawings folder too.
ui_expect_log "Browser opened " "the browser fitted to the design"
ui_sync # the rows' places logged after the fold
if grep -q "^Browser opened folded" "$UI_LOG" && ! ui_place_valid "Browser Root/Drawings/Drawing1"; then
  ui_mark
  ui_step "open the Drawings folder"       ui_click_logged "Browser arrow Root/Drawings"
  ui_expect_new "Browser Root/Drawings/Drawing1 at " "Drawing1 in the Browser"
else
  ui_expect_log "Browser Root/Drawings/Drawing1 at" "Drawing1 in the Browser"
fi
ui_wait_idle

echo "--- The drawing opened: its whole design's views out of date"
ui_mark
ui_step "open Drawing1 (double-click)"     ui_double_click_logged "Browser Root/Drawings/Drawing1"
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 2" "the drawing opened"
ui_expect_new "Drawing sheet tabs out of date: Sheet1 (1), Sheet2 (1)" "both tabs marked, Sheet2's not shown too"
ui_expect_new "Drawing view 1 out-of-date marker at " "view 1 has its marker"
ui_expect_new "Drawing view warnings: View 1 out of date: " "the status bar says it"
settled "Drawing view 1 out-of-date marker"
marker=$(grep -F "Drawing view 1 out-of-date marker at " "$UI_LOG" | tail -1)
[[ $marker == *": 1 not shown, 0 gone (clear)" ]] ||
  ui_fail "view 1's marker does not count one body not shown, clear of the rest: $marker"
echo "ok   it counts the one placement not shown and is clear of the views, labels and annotations"
grep -qF "Drawing view 2 out-of-date marker" "$UI_LOG" && ui_fail "the projected view has a marker of its own"
echo "ok   the projected view has no marker of its own"
no_refusal

echo "--- The marker reaches Update from Model"
ui_mark
ui_step "click view 1's marker"            ui_click_logged "Drawing view 1 out-of-date marker"
ui_expect_new "Drawing view 1 out-of-date marker clicked" "the marker clicked"
ui_expect_new "Drawing view 1 selected" "view 1 selected"
ui_expect_new "Drawing view 1 panel: out of date, 1 not shown, 0 gone" "its panel says it is out of date"
ui_expect_new "Drawing view 1 Update from Model shown" "Update from Model shown, with the keys"
ui_expect_new "Drawing panel drawingViewWarnOutOfDate at" "Warn When View Is Out of Date in its panel"

echo "--- The projected view traced to its base view"
settled "Drawing view 2"
ui_mark
ui_step "select the projected view"        ui_click_logged "Drawing view 2"
ui_expect_new "Drawing view 2 selected" "the projected view selected"
ui_expect_new "Drawing view 2 panel: out of date from view 1" "its panel traces it to view 1"
ui_expect_new "Drawing panel drawingViewSelectBase at" "Select Base View in its panel"
settled "Drawing panel drawingViewSelectBase"
ui_mark
ui_step "Select Base View"                 ui_click_logged "Drawing panel drawingViewSelectBase"
ui_expect_new "Drawing view 1 selected" "view 1 selected again"

echo "--- Warn When View Is Out of Date cleared"
ui_expect_new "Drawing panel drawingViewWarnOutOfDate at" "the check box in view 1's panel"
settled "Drawing panel drawingViewWarnOutOfDate"
ui_mark
ui_step "clear the check box"              ui_click_logged "Drawing panel drawingViewWarnOutOfDate"
ui_expect_new '"warn_out_of_date":false' "the view's warning turned off"
ui_expect_new "Drawing sheet tabs out of date: Sheet2 (1)" "Sheet1's tab no longer marked"
no_marker 1 "its warning off"
no_refusal
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Edit view 1 of Drawing1" "one undo step"
ui_expect_new "Drawing sheet tabs out of date: Sheet1 (1), Sheet2 (1)" "Sheet1's tab marked again"
ui_expect_new "Drawing view 1 out-of-date marker at " "the marker back"

echo "--- Update from Model"
settled "Drawing view 1 out-of-date marker"
ui_mark
ui_step "click view 1's marker"            ui_click_logged "Drawing view 1 out-of-date marker"
ui_expect_new "Drawing view 1 Update from Model shown" "Update from Model shown"
settled "Drawing panel drawingViewUpdate"
ui_mark
ui_step "Update from Model"                ui_click_logged "Drawing panel drawingViewUpdate"
ui_expect_new "Drawing view 1 updated from the model" "the button pressed"
ui_expect_new '"subject":{"type":"design"}' "what the 3D view shows asked for"
view_draws 1 3 "the three plates"
ui_expect_new "Drawing sheet tabs out of date: Sheet2 (1)" "Sheet1's tab clear, Sheet2's view still out of date"
no_marker 1 "brought up to date"
no_refusal
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Update view 1 of Drawing1" "one undo step"
view_draws 1 2 "Plate:3 away again"
ui_expect_new "Drawing sheet tabs out of date: Sheet1 (1), Sheet2 (1)" "out of date again"

echo "--- Include View Warnings"
ui_mark
ui_step "Include View Warnings (search)"   ui_command "Include View Warnings"
ui_expect_new "Drawing Include View Warnings: on" "the exports' markers on"
ui_mark
ui_step "Include View Warnings (search)"   ui_command "Include View Warnings"
ui_expect_new "Drawing Include View Warnings: off" "and off again"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI drawing stale views test"
