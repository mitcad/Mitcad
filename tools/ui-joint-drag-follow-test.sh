#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/joints.rs core/model/src/document/joints.rs core/solver/src/rigid.rs core/solver/src/solve.rs tools/cli
# A joint drag keeps the grabbed point under the pointer where the joints
# let it (mitcad#4053), on the reported case rebuilt by mitcad-cli: a plate
# (Component1:1, 200 x 150 x 10, grounded) and a box (Component2:1, 40 x 40
# x 30) on it with a planar joint (Joint1: the box's bottom on the plate's
# top), seen in the isometric view, where the plate's top is not square to
# the view.
#   - The pointer over the box: the hint "Drag to move Component2:1
#     (Joint1: tx, ty, rz)".
#   - A drag along the plate: at each move whose preview is shown, the
#     grabbed point is shown within 2 px of the pointer ("Drag preview of
#     Component2:1: grabbed point at (x, y), pointer at (x, y)" in the log).
#   - The release keeps it as one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-drag-follow-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-joint-drag-follow.XXXXXX)
FILE=$WORK/follow.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Component1 (O1): F1, F2 (Body1); Component2 (O2): F3, F4 (Body2); Joint1 F5.
sed "s/RECT/$RECT/g" > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Component1"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 150},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "create_component", "name": "Component2", "transform": {"translation": [80, 55, 10]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "ground_occurrence", "occurrence": "Component1:1"},
  {"cmd": "add_joint", "kind": "planar", "flip": true,
    "a": {"occurrence": "Component2:1", "geometry": {"body": "F4.b0", "face": "F4:start(RECT)"}},
    "b": {"occurrence": "Component1:1", "geometry": {"body": "F2.b0", "face": "F2:end(RECT)"}}},
  {"expect": {"query": {"query": "joints"}, "result": {"joints": [{"name": "Joint1", "state": "satisfied"}]}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since pattern: the lines since the mark that hold the pattern.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "isometric view (search)"        ui_command "Isometric View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F4.b0 in O2 at" "the box is shown"
ui_sync

echo "--- The pointer over the box: a planar joint's drag"
ui_mark
xdotool mousemove $(ui_logged_at "Body F4.b0 in O2")
ui_expect_new "Drag hint: Drag to move Component2:1 (Joint1: tx, ty, rz)" "over the box: its hint"

echo "--- A drag along the plate: the grabbed point stays under the pointer"
ui_mark
read -r fx fy <<< "$(ui_logged_at "Body F4.b0 in O2")"
xdotool mousemove "$fx" "$fy" mousedown 1
# Right and toward the viewer, then right and away: across the plate's top
# seen at an angle, each move given time for its preview.
for step in 1 2 3 4 5 6 7 8; do
  if [ "$step" -le 4 ]; then
    dx=$((14 * step)); dy=$((6 * step))
  else
    dx=$((56 + 10 * (step - 4))); dy=$((24 - 12 * (step - 4)))
  fi
  xdotool mousemove $((fx + dx)) $((fy + dy))
  sleep 0.4
done
ui_expect_new "Drag of Component2:1 started" "the drag takes the box"
ui_sync
ui_expect_new "Drag preview of Component2:1: grabbed point at (" "a preview shown" 30
previews=$(since "Drag preview of Component2:1: grabbed point at (")
count=$(wc -l <<< "$previews")
[ "$count" -ge 3 ] || ui_fail "only $count previews were shown: $previews"
far=$(sed -n 's/.*grabbed point at (\([-0-9.]*\), \([-0-9.]*\)), pointer at (\([-0-9.]*\), \([-0-9.]*\)).*/\1 \2 \3 \4/p' <<< "$previews" |
  awk '{ d = sqrt(($1 - $3) ^ 2 + ($2 - $4) ^ 2); if (d > 2) print d " px: " $0 }')
[ -z "$far" ] || ui_fail "the grabbed point was shown away from the pointer: $far"
# The box did move with the pointer (not a preview at the start only).
moved=$(sed -n 's/.*pointer at (\([-0-9.]*\), \([-0-9.]*\)).*/\1 \2/p' <<< "$previews" | tail -1)
read -r px py <<< "$moved"
first=$(sed -n 's/.*pointer at (\([-0-9.]*\), \([-0-9.]*\)).*/\1 \2/p' <<< "$previews" | head -1)
read -r qx qy <<< "$first"
awk -v a="$px" -v b="$qx" 'BEGIN { exit !(a - b > 30) }' ||
  ui_fail "the previews did not follow the drag: first pointer ($qx, $qy), last ($px, $py)"
echo "ok   $count previews, each with the grabbed point within 2 px of the pointer"
xdotool mouseup 1
ui_expect_new "Dragged Component2:1 to (" "the release kept" 30
since "Drag refused" && ui_fail "the drag was refused"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Drag Component2:1" "one undo step"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI joint drag follow test"
