#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/joints.rs core/solver/src/rigid.rs tools/cli
# Dragging components (mitcad#150): which bodies can be dragged, and why a
# drag does not start, on a design mitcad-cli makes:
#   - Base:1 (a 60 x 40 x 10 block, grounded); Pin:1 (a 10 x 10 x 20
#     block) on it with a revolute joint (Joint1); Fixed:1 held where it is
#     by a rigid as-built joint to the base (AsBuiltJoint1); Clip:1 in a
#     rigid group with the base; Plate:1 without joints; Multi:1 with two
#     bodies (Multi, Body1); a body of the root (Body2); Cover:1 without
#     joints, overlapping a corner of the plate.
#   - The pointer over the pin: the hint "Drag to move Pin:1 (Joint1: rz)"
#     (the pointer stays the picking one); over the base no hint; over the plate the
#     pose hint (mitcad#5166).
#   - A left drag on each body that cannot be dragged says why in the
#     status bar ("Drag refused: <why>" in the log): nothing moves and no
#     window selection starts.
#   - With a command open, a drag on the pin says to close it.
#   - The pin still drags. A component without joints drags at once, its
#     Assembly Pose off (mitcad#5166): the release poses it for the
#     session (its Browser row's marker shows the move arrows, the design
#     stays saved: Ctrl+W closes it without asking); Esc during the drag
#     puts it back. The plate's and the cover's Browser rows selected
#     (Ctrl+click), a drag on the cover poses both by the same translation
#     (mitcad#5418); with the grounded base and the plate selected, a drag
#     on the plate moves nothing and says the base is grounded. Opened
#     read-only, the window is at the Mode Play (mitcad#5279): the pin's
#     drag shows it moved and keeps nothing, the plate is posed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drag-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-drag.XXXXXX)
FILE=$WORK/drag.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# A component's first body is named after it (mitcad#5791): Base (C1, O1):
# F1, F2 (Base); Pin (C2, O2): F3, F4 (Pin); Fixed (C3, O3): F5, F6
# (Fixed); Plate (C4, O4): F7, F8 (Plate); Multi (C5, O5): F9, F10
# (Multi), F11, F12 (Body1); Clip (C6, O6): F13, F14 (Clip); the root:
# F15, F16 (Body2); Cover (C7, O7): F17, F18 (Cover), over the plate's
# corner away from the viewer of the fitted view (looking along -1, 1, -1):
# on the screen each one's middle stays about 11 mm (some 20 pixels) from
# the other's nearest edge, so that the hover there picks its own body,
# not the other's edge (over the plate's other corner the cover's top edge
# came within 7 pixels of the plate's middle). The pin's joint stands it
# off the base's middle, so that neither hides the other's middle in the
# view.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Base"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Pin", "transform": {"translation": [100, -100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Fixed", "transform": {"translation": [0, 100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Plate", "transform": {"translation": [100, 100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Multi", "transform": {"translation": [-100, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F9", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F9", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [30, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F11", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Clip", "transform": {"translation": [0, -100, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F13", "corner": [0, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F13", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F15", "corner": [-100, -100], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F15", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Cover", "transform": {"translation": [118, 118, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F17", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F17", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Base:1"},
  {"cmd": "add_joint", "kind": "revolute", "flip": true,
    "a": {"occurrence": "Pin:1", "geometry": {"body": "F4.b0", "face": "F4:start(RECT)"}},
    "b": {"occurrence": "Base:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"},
          "frame_override": {"origin": [50, 20, 10]}}},
  {"cmd": "add_as_built_joint", "kind": "rigid", "a": "Fixed:1", "b": "Base:1"},
  {"cmd": "add_rigid_group", "occurrences": ["Clip:1", "Base:1"]},
  {"expect": {"occurrence": "Pin:1", "body": "Pin", "center": [50, 20, 20], "tolerance": 1e-6}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# hover "body" "hint" description: the pointer over a body's middle; the
# app logs the hint it shows ("none" without one).
hover() {
  ui_mark
  xdotool mousemove $(ui_logged_at "Body $1")
  ui_expect_new "Drag hint: $2" "$3"
}

# refused "body" "why" description: a left drag on a body that does not
# drag: the reason, and neither a drag nor a window selection (leftwards,
# a window would take the body it crosses: see the Shift drag below).
refused() {
  ui_mark
  ui_drag_from "Body $1" -80 -40
  ui_expect_new "Drag refused: $2" "$3"
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^(Drag of |Dragged |Selected: )"; then
    ui_fail "$3: the drag moved or selected something"
  fi
  echo "ok   nothing moved or selected"
}

# ctrl_click_logged "text": a Ctrl+click at the last "<text> at x,y" (a
# Browser row added to the selection).
ctrl_click_logged() {
  local at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  xdotool mousemove $at keydown ctrl click 1 keyup ctrl
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F4.b0 in O2 at" "the pin is shown"

echo "--- The pointer over the bodies: which drag"
hover "F4.b0 in O2" "Drag to move Pin:1 (Joint1: rz)" "over the pin: its hint"
hover "F2.b0 in O1" "none" "over the grounded base: no hint"
hover "F4.b0 in O2" "Drag to move Pin:1 (Joint1: rz)" "over the pin again"
hover "F8.b0 in O4" "Drag to pose Plate:1 (Assembly Pose: no timeline feature)" \
  "over the plate without joints: the pose hint (mitcad#5166)"

echo "--- With Shift, a drag on a body selects with a window"
ui_mark
xdotool keydown shift
ui_drag_from "Body F8.b0 in O4" -80 -40
xdotool keyup shift
ui_expect_new "Selected: " "a window selection"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^(Drag refused: |Drag of )"; then
  ui_fail "the Shift drag was taken for a component drag"
fi
ui_step "clear the selection (Esc)"      ui_key Escape

echo "--- Drags that do not start, and why"
refused "F2.b0 in O1" "Base:1 is grounded" "the base is grounded"
refused "F14.b0 in O6" "Clip:1 is in a rigid group with Base:1, which is grounded" \
  "the clip moves with the grounded base"
refused "F6.b0 in O3" "Fixed:1 cannot move: AsBuiltJoint1 is rigid" "the fixed part is held by its rigid joint"
refused "F12.b0 in O5" "Body1 is a body of Multi: bodies move only with their component" \
  "a body of a component with several bodies"
refused "F16.b0" "Bodies of the root component do not move" "a body of the root"

echo "--- A command open: the pin does not drag"
ui_mark
ui_step "joint (J)"                      ui_key j
ui_expect_new "Command Joint started" "Joint started"
refused "F4.b0 in O2" "Close the command to drag components" "close the command first"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Joint cancelled" "Joint cancelled"

echo "--- The pin still drags"
ui_mark
ui_step "drag the pin sideways"          ui_drag_from "Body F4.b0 in O2" 80 0
ui_expect_new "Drag of Pin:1 started" "the drag takes the pin"
ui_expect_new "Dragged Pin:1 to (" "the drag kept"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"

echo "--- A component without joints drags at once, posed for the session (mitcad#5166)"
hover "F18.b0 in O7" "Drag to pose Cover:1 (Assembly Pose: no timeline feature)" "over the cover: the pose hint"
ui_mark
ui_step "drag the plate off the cover"   ui_drag_from "Body F8.b0 in O4" -80 -40
ui_expect_new "Drag of Plate:1 started at (" "the drag takes the plate, its Assembly Pose off"
ui_expect_new "Posed Plate:1 by (" "the release poses the plate"
ui_expect_new "Browser assembly pose marker Root/Plate:1: on" "its Browser row shows the move arrows"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^(Dragged |Drag refused: |Selected: )"; then
  ui_fail "the plate's drag was a joint drag, a refusal or a window selection"
fi

echo "--- Esc during the drag puts the cover back"
ui_mark
read -r cx cy <<< "$(ui_logged_at "Body F18.b0 in O7")"
ui_apart "$cx" "$cy"
xdotool mousemove "$cx" "$cy" mousedown 1
for i in 1 2 3 4 5 6; do
  xdotool mousemove $((cx + 10 * i)) $((cy + 6 * i))
  sleep 0.08
done
ui_expect_new "Drag of Cover:1 started at (" "the drag takes the cover"
ui_key Escape
ui_expect_new "Drag of Cover:1 cancelled" "Esc cancels the drag"
xdotool mousemove $((cx + 80)) $((cy + 48))
xdotool mouseup 1
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" |
  grep -E "^(Posed Cover:1|Browser assembly pose marker Root/Cover:1: on|Selected: |Command .* started)"; then
  ui_fail "the cancelled drag posed the cover, selected or started something"
fi
echo "ok   the cover stays where it is built"

echo "--- Two selected components drag together (mitcad#5418)"
ui_step "the plate's row"                ui_click_logged "Browser Root/Plate:1"
ui_expect_new "Selected: 1 component" "the plate selected"
ui_mark
ui_step "and the cover's (Ctrl+click)"   ctrl_click_logged "Browser Root/Cover:1"
ui_expect_new "Selected: 2 components" "the plate and the cover selected"
# The Selection card over the view may cover the cover's middle (mitcad#5991):
# Fit frames the selection in the room the cards leave.
ui_mark
ui_step "fit the selection (F6)"         ui_key F6
ui_expect_new "Fit: the selection" "the plate and the cover framed"
hover "F18.b0 in O7" "Drag to pose Plate:1 and Cover:1 together (Assembly Pose: no timeline feature)" \
  "over the cover: the hint names both"
ui_mark
ui_step "drag the cover"                 ui_drag_from "Body F18.b0 in O7" 60 30
ui_expect_new "Drag of Plate:1, Cover:1 started at (" "the drag takes both, the cover grabbed"
ui_expect_new "Posed Plate:1, Cover:1 by (" "the release poses both by the same translation"
ui_expect_new "Browser assembly pose marker Root/Cover:1: on" "the cover's row shows the move arrows"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^(Dragged |Drag refused: |Posed Cover:1 by |Posed Plate:1 by )"; then
  ui_fail "the drag of both was a joint drag, a refusal or a pose of one"
fi
# The plate was posed before the drag, the cover was not (mitcad#7378).
ui_mark
ui_step "undo the drag of both"          ui_key ctrl+z
ui_expect_new "Undo: Pose Plate:1, Cover:1" "one Undo takes the drag of both back"
ui_expect_new "Browser assembly pose marker Root/Cover:1: none" "the cover is not posed again"
ui_mark
ui_step "redo it"                        ui_key ctrl+y
ui_expect_new "Redo: Pose Plate:1, Cover:1" "one Redo makes it again"
ui_expect_new "Browser assembly pose marker Root/Cover:1: on" "the cover posed again"
echo "--- A grounded component in the selection: nothing drags, the status bar says why"
ui_step "the base's row"                 ui_click_logged "Browser Root/Base:1"
ui_expect_new "Selected: 1 component" "the base selected"
ui_mark
ui_step "and the plate's (Ctrl+click)"   ctrl_click_logged "Browser Root/Plate:1"
ui_expect_new "Selected: 2 components" "the base and the plate selected"
refused "F8.b0 in O4" "The selected components do not drag together: Base:1 is grounded" \
  "the grounded base keeps the plate from dragging with it"
ui_step "clear the selection (Esc)"      ui_key Escape

echo "--- Read-only: the pin's drag shows it moved and keeps nothing"
ui_mark
# Opening the open design again only brings it forward (mitcad#1172): close
# it first, so Open Read-Only reads it into the empty design left.
ui_step "close (Ctrl+W)"                 ui_key ctrl+w
ui_expect_new "Document closed" "closed: an empty design"
ui_step "open read-only (search)"        ui_command "Open Read-Only"
ui_step "the design"                     ui_type_path "Open Read-Only" "$FILE"
ui_focus_main
ui_expect_new "Edit lock: drag.mitcad opened read-only, without an edit lock" "opened read-only" 20
ui_wait_idle
# A read-only window is at the Mode Play (mitcad#5279): the pin's drag shows
# it turned on its joint and keeps nothing; the plate is posed, as a pose
# keeps nothing either.
ui_expect_log "Mode: Play (the design is read-only)" "the read-only window at Play"
ui_mark
ui_step "drag the pin read-only"         ui_drag_from "Body F4.b0 in O2" 80 0
ui_expect_new "Drag of Pin:1 started at (" "the drag takes the pin"
ui_expect_new "Play: Pin:1 shown moved along its joints, nothing kept" "shown moved, nothing kept"
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^Dragged Pin:1"; then
  ui_fail "the read-only drag of the pin was kept"
fi
ui_mark
ui_step "drag the plate read-only"       ui_drag_from "Body F8.b0 in O4" -80 -40
ui_expect_new "Posed Plate:1 by (" "read-only: the plate without joints is posed"
ui_mark
ui_step "undo the pose read-only"        ui_key ctrl+z
ui_expect_new "Undo: Pose Plate:1" "read-only: Undo takes the pose back"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI drag test"
