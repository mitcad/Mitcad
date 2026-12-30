#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MaterialCommands.cpp app/MainWindow.cpp app/MainWindowMoveFace.cpp app/browser/BrowserController.cpp app/print/MaterialMenuChoices.cpp core/model/src/document/feature_appearances.rs core/model/src/document/bodies.rs core/model-api/src/feature_appearances.rs tools/cli
# Appearance's Faces takes a Timeline feature (mitcad#5754, GitHub
# mitcad/Mitcad#1794), through the real UI, in the Docked and the Floating
# layout, on a 60 x 40 x 10 plate (Box1) with Emboss1 raising two of three
# rectangles of Sketch1 out of its top:
#   - Emboss1's Timeline cell hovered: the faces its hover highlights (N).
#   - Appearance with its Faces input active: Emboss1 clicked on the
#     Timeline goes in as the feature itself, named by its name; Paint -
#     Red and OK send it in one undo step, and the view paints exactly
#     those N faces red, no other face of the plate.
#   - Undo takes the red away, Redo brings it back; the saved design keeps
#     the link (`feature_appearances`).
#   - Emboss1 edited outside the window (mitcad-cli: the third rectangle
#     added, the first taken away): opened again, the view paints the
#     faces Emboss1's hover highlights now, without picking them again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-appearance-feature-faces-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-appearance-feature-faces.XXXXXX") || exit 2
MADE=$WORK/made.mitcad
FILE=$WORK/plate.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R1='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
R2='r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}'
R3='r{c17[c20,c18],c18[c17,c19],c19[c18,c20],c20[c19,c17]}'

# expect_file filter expected description: a jq filter on the saved file.
expect_file() {
  local actual
  actual=$(jq -c "$1" "$FILE") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# hover_emboss: hovers Emboss1's Timeline cell; HOVERED is how many faces
# its hover highlights.
hover_emboss() {
  ui_mark
  ui_step "hover Emboss1 on the timeline"    xdotool mousemove $(ui_logged_at "Timeline Emboss1")
  ui_expect_new "Timeline hover highlighted: F3 " "Emboss1's hover highlights its faces"
  HOVERED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    sed -n 's/^.*Timeline hover highlighted: F3 \([0-9]*\)$/\1/p' | tail -1)
  [ "${HOVERED:-0}" -gt 0 ] || ui_fail "Emboss1's hover highlights no face"
}

# The plate, the sketch and Emboss1 of R1 and R2.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 60, "width": 40, "height": 10, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [5, 5], "width": 10, "height": 5},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [20, 5], "width": 10, "height": 5},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [40, 25], "width": 10, "height": 5},
  {"cmd": "add_feature", "def": {"type": "emboss", "profiles": [
      {"sketch": "F2", "region": "$R1"}, {"sketch": "F2", "region": "$R2"}],
    "face": {"body": "F1.b0", "face": "F1:top"}, "depth": 2}},
  {"expect": {"feature": "Emboss1", "status": "ok"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$MADE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# Emboss1 of R2 and R3: the third rectangle added, the first taken away.
cat > "$WORK/edit.json" << EOF
[
  {"cmd": "edit_feature", "uid": "F3", "def": {"type": "emboss", "profiles": [
      {"sketch": "F2", "region": "$R2"}, {"sketch": "F2", "region": "$R3"}],
    "face": {"body": "F1.b0", "face": "F1:top"}, "depth": 2}},
  {"expect": {"feature": "Emboss1", "status": "ok"}},
  {"expect": {"query": {"query": "bodies"}, "at": "0.face_appearances.0.faces", "some": "F3:end($R3)"}},
  {"expect": {"query": {"query": "bodies"}, "at": "0.face_appearances.0.faces", "none": "F3:end($R1)"}}
]
EOF

ui_start_display

for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "--- The $chrome layout"
  cp "$MADE" "$FILE"
  ui_start_app --open "$FILE" "--chrome=$chrome"
  ui_expect_log "Opened $FILE" "the plate opened"
  ui_expect_log "Timeline Emboss1 at" "the timeline lists Emboss1"
  hover_emboss
  before=$HOVERED
  echo "ok   Emboss1's hover highlights $before faces"
  ui_step "the pointer off the timeline"     xdotool mousemove $(ui_view_at 50 50)
  if grep -q "View face looks: F1.b0" "$UI_LOG"; then
    ui_fail "a face of the plate is painted before the Appearance"
  fi
  echo "ok   no face has an appearance of its own yet"

  ui_mark
  ui_step "Appearance (search)"              ui_command "Appearance"
  ui_expect_new "Command search chose solid.appearance" "the Appearance tool"
  ui_step "the Faces input"                  ui_click_logged "Panel Appearance input faces"
  ui_mark
  ui_step "click Emboss1 on the timeline"    ui_click_logged "Timeline Emboss1"
  ui_expect_new "Appearance Faces: 1 feature [feature F3]" "Emboss1 goes into Faces as the feature"
  ui_step "the picker: Paint - Red"          ui_picker_choose "Panel Appearance input value" "Appearance picker" "Paint - Red"
  ui_mark
  ui_step "OK (Enter)"                       ui_key Return
  ui_expect_new "Appearance paint_red for 0 body(ies), 1 feature(s)" "OK gives Emboss1's faces the appearance"
  ui_expect_new "View face looks: F1.b0 paint_red $before" "the view paints the $before faces its hover shows"
  ui_step "Escape (clear the selection)"     ui_key Escape

  ui_mark
  ui_step "undo"                             ui_key ctrl+z
  ui_expect_new "Undo: Set Appearance of Emboss1" "one undo step"
  ui_expect_new "View face looks: none" "the faces show the plate's look again"
  ui_mark
  ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
  ui_expect_new "Redo: Set Appearance of Emboss1" "redone"
  ui_expect_new "View face looks: F1.b0 paint_red $before" "red again"
  ui_save_if_changed "$FILE"
  expect_file '.feature_appearances' '{"F3":"paint_red"}' "the design keeps Emboss1's appearance"
  expect_file '[.bodies[] | (.face_appearances // {} | length)]' '[0]' "and no face's own"
  ui_stop_app

  echo "--- Emboss1 edited: the third rectangle added, the first taken away"
  "$CLI" run "$WORK/edit.json" --open "$FILE" --save "$FILE" > "$WORK/edit.log" 2>&1 ||
    { cat "$WORK/edit.log"; ui_fail "mitcad-cli edit"; }
  ui_start_app --open "$FILE" "--chrome=$chrome"
  ui_expect_log "Opened $FILE" "the edited plate opened"
  hover_emboss
  after=$HOVERED
  [ "$after" = "$before" ] || ui_fail "two rectangles make $after faces, $before before"
  echo "ok   Emboss1's hover highlights $after faces, others among them"
  ui_step "the pointer off the timeline"     xdotool mousemove $(ui_view_at 50 50)
  ui_expect_log "View face looks: F1.b0 paint_red $after" "the view paints the faces Emboss1 makes now"
  ui_stop_app
done

ui_finish "UI Appearance of a feature's faces"
