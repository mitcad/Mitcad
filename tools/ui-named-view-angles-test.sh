#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/EditNamedView.cpp app/view/EditNamedView.hpp app/view/ViewAngles.hpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# Edit Named View… (mitcad#5476, Cloud report #2111) through the real UI,
# on a 60 x 40 x 20 mm block with a named view Detail that looks at the
# front:
#   - A named view's Browser menu has Edit Named View… after Update with
#     Current View; it opens the panel with Pitch, Yaw and Roll read from
#     the view (0, 0, 0 for the front), and the 3D view shows the view.
#   - Pitch 20, Yaw -30 previews the view from the front right above; OK
#     changes the named view (one undo step, Change Named View Detail);
#     Show View then turns the view there.
#   - Opened again, the panel reads 20, -30, 0; a Roll typed and Cancel
#     (Esc) put back the view shown before the panel, the named view
#     unchanged.
#   - Undo gives the front again; the angles typed again and saved, the
#     file keeps the view, and after the design is opened again the panel
#     reads 20, -30, 0 again. Pitch 90 shows the view exactly as the
#     orientation cube's Top face does.
#   - One click on a named view's row shows it (mitcad#5677, Cloud report
#     #2172): Detail, again after an orbit on the row already selected
#     (no slow-click rename starts), Home, Top, Front and Right. Ctrl and
#     Shift clicks, the arrow keys and a click on the Named Views folder's
#     row show none; F2 still renames Detail.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-named-view-angles.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE="$WORK/views.mitcad"
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/block.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_named_view", "name": "Detail", "eye": [30, -480, 10], "target": [30, 20, 10],
    "up": [0, 0, 1], "height": 120}
]
EOF
"$CLI" run "$WORK/block.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

expect_camera() { ui_expect_new "Camera direction $1" "$2" 8; }

# The view Detail as Pitch 20, Yaw -30, Roll 0 gives it: the camera looks
# along (-0.470, 0.814, -0.342), up (-0.171, 0.296, 0.940).
TURNED="-0.47 0.814 -0.342 up -0.171 0.296 0.94"

# open_panel: Edit Named View… from Detail's Browser menu.
open_panel() {
  ui_step "right-click Detail"             ui_click_logged "Browser Root/Named Views/Detail" 3
  ui_expect_new "Context menu: Show View | Update with Current View | Edit Named View… | Rename | Delete" \
    "the named view's menu has Edit Named View… after Update with Current View"
  ui_step "choose Edit Named View…"        ui_menu_choose "Edit Named View…"
  ui_expect_new "Editing named view Detail with Edit Named View" "the panel edits Detail"
}

# The view's place in the file: its eye and its up, rounded to a micrometre.
saved_view() {
  python3 -c 'import json, sys
d = json.load(open(sys.argv[1]))
v = [v for v in d["views"] if v["name"] == "Detail"][0]
print(" ".join("%.3f" % c for c in v["eye"] + v["up"]), "%g" % v["height"])' "$FILE"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "the block opened"
ui_expect_log "Camera direction -0.577 0.577 -0.577" "the camera starts isometric"
ui_step "select Named Views"               ui_click_logged "Browser Root/Named Views"
ui_step "expand it (Right)"                ui_key Right
ui_expect_log "Browser Root/Named Views/Detail at" "the browser lists Detail"

echo "--- Edit Named View…: Pitch 20, Yaw -30"
ui_mark
open_panel
ui_expect_new "Edit Named View Detail: pitch 0, yaw 0, roll 0" "the front reads 0, 0, 0"
expect_camera "0 1 0 up 0 0 1" "the 3D view shows Detail, the front"
ui_mark
ui_step "Pitch 20"                         ui_type_in "Panel Edit Named View input pitch" "20"
ui_step "Yaw -30"                          ui_type_in "Panel Edit Named View input yaw" "-30"
expect_camera "$TURNED" "the preview looks from the front right, above"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Changed named view Detail: pitch 20, yaw -30, roll 0" "OK changed Detail"
ui_expect_new "Done Edit Named View" "the panel closed"
ui_mark
ui_step "top view (search)"                ui_command "Top View"
expect_camera "0 0 -1 up 0 1 0" "looking from the top"
ui_mark
ui_step "double-click Detail (Show View)"  ui_double_click_logged "Browser Root/Named Views/Detail"
expect_camera "$TURNED" "Show View gives the changed view"

echo "--- Opened again, Cancel"
ui_mark
ui_step "top view (search)"                ui_command "Top View"
expect_camera "0 0 -1 up 0 1 0" "looking from the top"
ui_mark
open_panel
ui_expect_new "Edit Named View Detail: pitch 20, yaw -30, roll 0" "the panel reads the angles back"
expect_camera "$TURNED" "the 3D view shows Detail"
ui_mark
ui_step "Roll 45"                          ui_type_in "Panel Edit Named View input roll" "45"
ui_expect_new "Camera direction -0.47 0.814 -0.342 up " "the roll previews" 8
ui_mark
ui_step "Cancel (Esc)"                     ui_key Escape
ui_expect_new "Edit Named View: the view before it restored" "Cancel puts the view back"
expect_camera "0 0 -1 up 0 1 0" "the top view again"
grep -q "Changed named view Detail: pitch 20, yaw -30, roll 45" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "Cancel changed the named view"

echo "--- Undo, the file"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Change Named View Detail" "the change was one undo step"
ui_mark
ui_step "double-click Detail (Show View)"  ui_double_click_logged "Browser Root/Named Views/Detail"
expect_camera "0 1 0 up 0 0 1" "Detail looks at the front again"
ui_mark
open_panel
ui_expect_new "Edit Named View Detail: pitch 0, yaw 0, roll 0" "the panel reads the front again"
ui_step "Pitch 20"                         ui_type_in "Panel Edit Named View input pitch" "20"
ui_step "Yaw -30"                          ui_type_in "Panel Edit Named View input yaw" "-30"
expect_camera "$TURNED" "the preview"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Done Edit Named View" "the panel closed"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
# The eye 500 mm from the target, which with the height stays as it was.
[ "$(saved_view)" = "264.923 -386.899 181.010 -0.171 0.296 0.940 120" ] ||
  ui_fail "the file has Detail at '$(saved_view)'"
echo "ok   the file keeps the changed view, its distance and height"

ui_stop_app
echo "--- The design opened again"
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "opened again"
ui_step "select Named Views"               ui_click_logged "Browser Root/Named Views"
ui_step "expand it (Right)"                ui_key Right
ui_expect_log "Browser Root/Named Views/Detail at" "the browser lists Detail"
ui_mark
open_panel
ui_expect_new "Edit Named View Detail: pitch 20, yaw -30, roll 0" "the angles read back from the file"
ui_mark
ui_step "Pitch 90"                         ui_type_in "Panel Edit Named View input pitch" "90"
ui_step "Yaw 0"                            ui_type_in "Panel Edit Named View input yaw" "0"
expect_camera "0 0 -1 up 0 1 0 (orthographic)" "Pitch 90 is the orientation cube's Top"
ui_step "Cancel (Esc)"                     ui_key Escape
ui_expect_new "Edit Named View: the view before it restored" "Cancel"

echo "--- One click on a named view (mitcad#5677)"
# The named views shown since the mark ("View Detail", "View front", ...).
views_shown() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE "(^| )View (home|top|front|right|Detail)$"; }
# held_click KEY "row": a click on the row with the key held.
held_click() {
  local at
  at=$(ui_logged_at "$2") || ui_failed_within "$at"
  xdotool mousemove $at keydown "$1" click 1 keyup "$1"
}
ui_mark
ui_step "top view (search)"                ui_command "Top View"
expect_camera "0 0 -1 up 0 1 0" "looking from the top"
sleep 1 # no double-click with an earlier click
ui_mark
ui_step "click Detail"                     ui_click_logged "Browser Root/Named Views/Detail"
ui_expect_new "View Detail" "one click on Detail shows it"
expect_camera "$TURNED" "the 3D view shows Detail"
sleep 1
ui_mark
# (A middle drag alone pans in the default navigation; Shift orbits.)
xdotool keydown shift
ui_step "orbit (Shift + middle drag)"      ui_view_drag 2 50 50 40 60
xdotool keyup shift
ui_expect_new "Camera direction " "the view orbited away" 8
sleep 1
ui_mark
ui_step "click the selected Detail again"  ui_click_logged "Browser Root/Named Views/Detail"
ui_expect_new "View Detail" "a click on the selected row shows Detail again"
expect_camera "$TURNED" "back at Detail"
sleep 1.5 # past the double-click interval: a slow second click would rename now
grep -qF "Renaming " <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the click on the selected named view started a rename"
echo "ok   the second click started no rename"
for row in Home:home Top:top Front:front Right:right; do
  sleep 1
  ui_mark
  ui_step "click ${row%%:*}"               ui_click_logged "Browser Root/Named Views/${row%%:*}"
  ui_expect_new "View ${row##*:}" "one click on ${row%%:*} shows it"
done
sleep 1
ui_mark
ui_step "Ctrl+click Front"                 held_click ctrl "Browser Root/Named Views/Front"
sleep 0.5
ui_step "Shift+click Top"                  held_click shift "Browser Root/Named Views/Top"
sleep 0.5
ui_step "arrow keys (Down, Up)"            ui_key Down Up
sleep 1
ui_step "click the Named Views folder"     ui_click_logged "Browser Root/Named Views"
ui_wait_idle
sleep 1
[ "$(views_shown)" = 0 ] || ui_fail "a Ctrl or Shift click, an arrow key or the folder's row showed a named view"
echo "ok   Ctrl and Shift clicks, the arrow keys and the folder's row show no view"
ui_mark
ui_step "click Detail"                     ui_click_logged "Browser Root/Named Views/Detail"
ui_expect_new "View Detail" "Detail shown"
ui_mark
ui_step "rename (F2)"                      ui_key F2
ui_expect_new "Renaming Root/Named Views/Detail" "F2 still renames Detail"
ui_step "cancel the rename (Esc)"          ui_key Escape

ui_finish "UI named view angles test"
