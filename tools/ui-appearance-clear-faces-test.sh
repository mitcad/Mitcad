#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserAppearanceMenu.cpp app/browser/BrowserController.cpp app/print/MaterialMenuChoices.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp app/framework/TestDriver.cpp core/model/src/document/bodies.rs tools/cli
# Appearance ▸ Clear Face Appearances of the context menus (mitcad#5475)
# through the real UI, on three boxes of the default material (Steel, whose
# appearance is Steel - Satin):
#   - Body1: every face Steel - Polished, no appearance of the body's own.
#   - Body2: Brass - Polished of its own, its top face and one side
#     Steel - Polished.
#   - Body3: no face appearances.
# Checked:
#   - Body1's Browser row: Appearance ▸ has Clear Face Appearances above
#     More…; it takes every face's own away at once (the faces show the
#     material's Steel - Satin again), Body2's stay; one undo step brings
#     them back.
#   - Body3's row: Appearance ▸ has no Clear Face Appearances.
#   - Body1 and Body2 selected (by their rows), right-clicked in the view:
#     the view's menu clears both in
#     one undo step, and Body2 keeps its own Brass - Polished.
#   - The top face of Body1 selected in the view: only that face's own
#     goes, the others stay; one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-appearance-clear-faces-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-appearance-clear-faces.XXXXXX")
FILE=$WORK/boxes.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# expect_file filter expected description: a jq filter on the saved file.
expect_file() {
  local actual
  actual=$(jq -c "$1" "$FILE") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# expect_menu_end prefix ending description: the last line since the mark
# that has the prefix ends with `ending` (the labels' ellipsis matches three
# dots too).
expect_menu_end() {
  local line
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1" | tail -1 | sed "s/…/.../g")
  [[ $line == *"${2//…/...}" ]] || ui_fail "$3: '$line' does not end with '$2'"
  echo "ok   $3"
}

# (Nothing to save after an undo back to the saved design: the file holds it.)
save() {
  ui_save_if_changed "$FILE"
}

# The faces' own appearances of the saved file, per body: how many.
COUNTS='[.bodies[] | (.face_appearances // {} | length)]'

# Three 40 x 20 x 20 boxes 10 mm apart along X; Body1's six faces and two
# of Body2's Steel - Polished, Body2 Brass - Polished of its own.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-75, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [35, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "set_face_appearance", "uid": "F1.b0",
    "faces": ["F1:top", "F1:bottom", "F1:side0", "F1:side1", "F1:side2", "F1:side3"],
    "appearance": "steel_polished"},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "brass_polished"},
  {"cmd": "set_face_appearance", "uid": "F2.b0", "faces": ["F2:top", "F2:side0"],
    "appearance": "steel_polished"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
expect_file "$COUNTS" '[6,2,0]' "the design as made: six faces of Body1, two of Body2"

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F1.b0 at" "the boxes are in the view"
ui_expect_log "Body F3.b0 at" "and the third"
ui_expect_log "Browser Root/Bodies/Body3 at" "the browser lists the bodies"

echo "--- Body1's Browser row: every face's own goes at once, one undo step"
ui_mark
ui_step "right-click Body1's row"          ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "Appearance > Clear Face Appearances" ui_menu_choose "Appearance" "Clear Face Appearances"
expect_menu_end "Context menu Appearance: " "| Clear Face Appearances | More…" \
  "Clear Face Appearances is offered above More…"
ui_expect_new "Clear face appearances from menu: 1 bodies" "cleared from the menu"
save
expect_file "$COUNTS" '[0,2,0]' "Body1's faces have no appearance of their own, Body2's keep theirs"
expect_file '[.bodies[] | .appearance]' '[null,"brass_polished",null]' \
  "Body1 shows its material's look, Body2 keeps its own"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Clear Face Appearances of Body1" "one undo step"
save
expect_file "$COUNTS" '[6,2,0]' "the undo brings Body1's six faces back"
expect_file '[.bodies[0].face_appearances[]] | unique' '["steel_polished"]' "all Steel - Polished again"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- A body without face appearances: no Clear Face Appearances"
ui_mark
ui_step "right-click Body3's row"          ui_click_logged "Browser Root/Bodies/Body3" 3
ui_step "open Appearance"                  ui_menu_choose "Appearance"
ui_expect_new "Context menu Appearance: " "the submenu opened"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Context menu Appearance: " | grep -qF "Clear Face Appearances"; then
  ui_fail "Body3's Appearance offers Clear Face Appearances"
fi
echo "ok   not offered for a body without face appearances"
expect_menu_end "Context menu Appearance: " "| More…" "More… still last"
ui_step "Escape (close the submenu)"       ui_key Escape
ui_step "Escape (close the menu)"          ui_key Escape
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- The view's menu on two selected bodies: one undo step"
# Selected whole by their rows (a click at the logged place in the view
# picks an edge); a right click in the view on a selected body keeps them.
ui_mark
ui_step "click Body1's row"                ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Browser selected: Root/Bodies/Body1" "Body1 selected"
ui_step "Ctrl+click Body2's row"           xdotool mousemove $(ui_logged_at "Browser Root/Bodies/Body2") keydown ctrl click 1 keyup ctrl
ui_expect_new "Browser selected: Root/Bodies/Body1, Root/Bodies/Body2" "Body1 and Body2 selected"
ui_mark
ui_step "right-click Body2 in the view"    ui_click_logged "Body F2.b0" 3
ui_expect_new "Context menu: " "the view's context menu opened"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Selected: 1 edge"; then
  ui_fail "the right click replaced the two bodies with an edge"
fi
echo "ok   the two bodies stay selected"
ui_step "Appearance > Clear Face Appearances" ui_menu_choose "Appearance" "Clear Face Appearances"
ui_expect_new "Clear face appearances from menu: 2 bodies" "both cleared from the view's menu"
save
expect_file "$COUNTS" '[0,0,0]' "no face of Body1 or Body2 has an appearance of its own"
expect_file '[.bodies[] | .appearance]' '[null,"brass_polished",null]' "Body2 keeps its own Brass - Polished"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Clear Face Appearances" "one undo step takes both back"
save
expect_file "$COUNTS" '[6,2,0]' "the faces' own appearances are back"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- A face in the view: its own only"
ui_mark
read -r fx fy <<< "$(ui_logged_at "Body F1.b0")"
# The logged place is where the body's corner nearest the camera is: its top
# face is above it.
ui_step "click the top face of Body1"      xdotool mousemove "$fx" $((fy - 20)) click 1
ui_expect_new "Selected: 1 face [face" "a face of Body1 selected"
ui_mark
ui_step "right-click the selected face"    xdotool mousemove "$fx" $((fy - 20)) click 3
ui_expect_new "Context menu: " "the view's context menu opened"
ui_step "Appearance > Clear Face Appearances" ui_menu_choose "Appearance" "Clear Face Appearances"
ui_expect_new "Context menu Appearance checked: Steel - Polished" "the face shows its own Steel - Polished"
ui_expect_new "Clear face appearances from menu: 0 bodies, 1 faces" "the face's own cleared"
save
expect_file "$COUNTS" '[5,2,0]' "the face lost its own, Body1's other five keep theirs"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Clear Appearance of Face of Body1" "one undo step"
save
expect_file "$COUNTS" '[6,2,0]' "the face's own appearance is back"
ui_step "Escape (clear the selection)"     ui_key Escape

ui_finish "UI Appearance clear faces"
