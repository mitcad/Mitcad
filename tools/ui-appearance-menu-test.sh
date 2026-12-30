#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserAppearanceMenu.cpp app/browser/BrowserController.cpp app/print/MaterialMenuChoices.cpp app/print/AppearancePicker.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# Appearance ▸ of the context menus (mitcad#4924, GitHub mitcad/Mitcad#1674)
# through the real UI, on three boxes of the default material (Steel, whose
# appearance is Steel - Satin), with a fresh profile (no recent
# appearances):
#   - The view's menu on Body1: Appearance ▸ lists Steel - Satin (checked:
#     what Body1 shows), then the library's classes (Metal ▸ first), then
#     More…; Metal ▸ Brass - Polished assigns it at once, without the
#     Appearance tool, one undo step; Ctrl+Z takes it back.
#   - Body1 and Body2 picked in the Browser: Appearance ▸ offers Brass -
#     Polished as a recent appearance; one pick gives both bodies it, one
#     undo step; redone.
#   - The check mark: Body1's menu checks Brass - Polished; Body1 and Body3
#     together, of different appearances, check nothing.
#   - A face of Body3 picked in the view: Appearance ▸ Metal ▸ Copper gives
#     the face its own appearance, the body keeps its own; one undo step.
#   - Appearance ▸ More… of Body3's Browser row starts the Appearance tool
#     for Body3, as Appearance… did before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-appearance-menu-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-appearance-menu.XXXXXX") || exit 2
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

# no_tool description: the pick since the mark started no Appearance tool.
no_tool() {
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q -e "Appearance tool for " -e "Appearances dialog opened"; then
    ui_fail "$1"
  fi
  echo "ok   no tool started, no window opened"
}

# (Nothing to save after an undo back to the saved design: the file holds it.)
save() {
  ui_save_if_changed "$FILE"
}

# Three 40 x 20 x 20 boxes 10 mm apart along X.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-75, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [35, -10],
    "length": 40, "width": 20, "height": 20, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F1.b0 at" "the boxes are in the view"
ui_expect_log "Body F3.b0 at" "and the third"
ui_expect_log "Browser Root/Bodies/Body3 at" "the browser lists the bodies"

echo "--- The view's menu: a library appearance by class, one undo step"
ui_mark
ui_step "right-click Body1 in the view"    ui_click_logged "Body F1.b0" 3
ui_expect_new "Context menu: " "the view's context menu opened"
ui_step "Appearance > Metal > Brass - Polished" ui_menu_choose "Appearance" "Metal" "Brass - Polished"
ui_expect_new "Context menu Appearance: Steel - Satin | Metal | " \
  "the design's appearance, then the library's by class (a fresh profile: no recent ones)"
expect_menu_end "Context menu Appearance: " "| More…" "More… last"
ui_expect_new "Context menu Appearance checked: Steel - Satin" "Steel - Satin, what Body1 shows, is checked"
ui_expect_new "Context menu Appearance Metal: " "Metal lists the library's metals"
ui_expect_new "Appearance assigned from menu: Brass - Polished to 1 bodies" "Brass - Polished assigned at once"
no_tool "the pick started the Appearance tool"
save
expect_file '[.bodies[] | .appearance]' '["brass_polished",null,null]' "Body1 is Brass - Polished, the others as they were"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Set Appearance of Body1" "one undo step"
save
expect_file '[.bodies[] | .appearance]' '[null,null,null]' "Body1 has its material's appearance again"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- Two bodies picked: the recent appearance, one undo step"
ui_mark
ui_step "click Body1"                      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Browser selected: Root/Bodies/Body1" "Body1 selected"
ui_step "Ctrl+click Body2"                 xdotool mousemove $(ui_logged_at "Browser Root/Bodies/Body2") keydown ctrl click 1 keyup ctrl
ui_expect_new "Browser selected: Root/Bodies/Body1, Root/Bodies/Body2" "Body1 and Body2 selected"
ui_mark
ui_step "right-click Body2"                ui_click_logged "Browser Root/Bodies/Body2" 3
ui_step "Appearance > Brass - Polished"    ui_menu_choose "Appearance" "Brass - Polished"
ui_expect_new "Context menu Appearance: Steel - Satin | Brass - Polished | Metal | " \
  "the design's appearance, then the recent one, then the library's by class"
ui_expect_new "Context menu Appearance recent: Brass - Polished" "Brass - Polished is offered as a recent one"
ui_expect_new "Context menu Appearance checked: Steel - Satin" "both bodies show Steel - Satin: checked"
ui_expect_new "Appearance assigned from menu: Brass - Polished to 2 bodies" "one pick gives both"
no_tool "the pick started the Appearance tool"
save
expect_file '[.bodies[] | .appearance]' '["brass_polished","brass_polished",null]' "Body1 and Body2 have it, Body3 not"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Appearance" "one undo step takes both back"
save
expect_file '[.bodies[] | .appearance]' '[null,null,null]' "both have their material's appearance again"
ui_mark
ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
save
expect_file '[.bodies[] | .appearance]' '["brass_polished","brass_polished",null]' "redone: both have it again"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- The check mark: one appearance for all targets only"
ui_mark
ui_step "right-click Body1"                ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "open Appearance"                  ui_menu_choose "Appearance"
ui_expect_new "Context menu Appearance checked: Brass - Polished" "Body1's Brass - Polished is checked"
ui_step "Escape (close the submenu)"       ui_key Escape
ui_step "Escape (close the menu)"          ui_key Escape
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "click Body1"                      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Browser selected: Root/Bodies/Body1" "Body1 selected"
ui_step "Ctrl+click Body3"                 xdotool mousemove $(ui_logged_at "Browser Root/Bodies/Body3") keydown ctrl click 1 keyup ctrl
ui_expect_new "Browser selected: Root/Bodies/Body1, Root/Bodies/Body3" "Body1 and Body3 selected"
ui_mark
ui_step "right-click Body3"                ui_click_logged "Browser Root/Bodies/Body3" 3
ui_step "open Appearance"                  ui_menu_choose "Appearance"
ui_expect_new "Context menu Appearance checked: none" "Brass - Polished and Steel - Satin: nothing checked"
ui_step "Escape (close the submenu)"       ui_key Escape
ui_step "Escape (close the menu)"          ui_key Escape
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- A face: its own appearance, the body keeps its own"
ui_mark
read -r fx fy <<< "$(ui_logged_at "Body F3.b0")"
# The logged place is where the body's corner nearest the camera is: its top
# face is above it.
ui_step "click the top face of Body3"      xdotool mousemove "$fx" $((fy - 20)) click 1
ui_expect_new "Selected: 1 face [face" "a face of Body3 selected"
ui_mark
ui_step "right-click the selected face"    xdotool mousemove "$fx" $((fy - 20)) click 3
ui_expect_new "Context menu: " "the view's context menu opened"
ui_step "Appearance > Metal > Copper"      ui_menu_choose "Appearance" "Metal" "Copper"
ui_expect_new "Context menu Appearance checked: Steel - Satin" "the face shows its body's Steel - Satin"
ui_expect_new "Appearance assigned from menu: Copper to 0 bodies, 1 faces" "the face got Copper at once"
no_tool "the pick started the Appearance tool"
save
expect_file '[.bodies[2].appearance, ([.bodies[2].face_appearances[]?])]' '[null,["copper"]]' \
  "the face has Copper as its own, Body3 keeps its own"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "right-click Body3's row"          ui_click_logged "Browser Root/Bodies/Body3" 3
ui_step "Appearance > Clear Face Appearances" ui_menu_choose "Appearance" "Clear Face Appearances"
ui_expect_new "Clear face appearances from menu: 1 bodies" "cleared from the menu"
save
expect_file '.bodies[2] | has("face_appearances")' 'false' "Body3's face lost its own Copper"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Clear Face Appearances of Body3" "one undo step"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Set Appearance of Face of Body3" "one undo step"
save
expect_file '.bodies[2] | has("face_appearances")' 'false' "the face has no appearance of its own again"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- More… starts the Appearance tool"
ui_mark
ui_step "right-click Body3's row"          ui_click_logged "Browser Root/Bodies/Body3" 3
ui_step "Appearance > More..."             ui_menu_choose "Appearance" "More..."
ui_expect_new "Appearance tool for F3.b0" "the Appearance tool for Body3"
ui_expect_new "Appearance Bodies: 1 body [body F3.b0]" "Body3 in its Bodies"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Appearances dialog opened"; then
  ui_fail "More… opened the Appearances window"
fi
echo "ok   no window opened"
ui_step "Cancel (Escape)"                  ui_key Escape

ui_finish "UI Appearance menu"
