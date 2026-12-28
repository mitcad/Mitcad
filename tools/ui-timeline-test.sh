#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/NoticeLevel.cpp app/framework/CommandPanel.cpp app/MainWindow.cpp core/model/src/document/import_notes.rs
# The timeline (U3) through the real UI, with the volumes the model reports:
#   - A failed feature: its cell red with its badge, hovered and selected
#     too (mitcad#961), its tooltip, the status bar's summary that goes to
#     it, and Delete without dependents.
#   - Suppress and unsuppress; the history marker dragged back (one undo
#     step), the playback buttons, Roll Timeline Marker Here.
#   - Reorder by dragging: a plane goes first; a fillet cannot go before
#     its body, and nothing changes.
#   - Rename in place, edit by double-click, a click selecting the
#     feature's body, Find in Browser, Delete with its dependents (the
#     dialog: Cancel, then Delete All), undo.
#   - A warning (P9): a plane at 90 radians is yellow, its level the same
#     on every surface (mitcad#1040: the Browser row, the status line, the
#     selection card, the panel's warning box), and its tooltip and its
#     panel's preview say why; a boss's rim under a spherical cap rounded
#     to the cap's pole, built 0.1 % smaller with a sliver of the cap left,
#     is a warning that says so (mitcad#1783); a half boss's arc edge bevelled
#     by its radius, built 0.1 % smaller with the sliver taken away, is
#     information, not yellow (mitcad#1106); a rib's full round, built at
#     its size, has no status.
#   - The mouse wheel over a timeline longer than the window scrolls it
#     sideways and stops at both ends (mitcad#826).
#   - Timeline groups (P9): a Shift+click run grouped, folded into one
#     cell and opened again, renamed, saved.
#   - The faces features made (mitcad#28): a click on a fillet highlights
#     its rounded face, a Shift+click run the faces of each feature in it;
#     Esc and a click in the view clear it; a chamfer after the marker or
#     suppressed highlights nothing.
#   - A fillet's and a chamfer's picked edges where they were (mitcad#957):
#     a click on the block's fillet and chamfer logs their edges drawn; Esc
#     takes them away (a fillet of four edges: ui-timeline-inspection).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-test.sh [screenshot.png]
# check-all sources: tools/cli
# check-all sources: app/MainWindowFeatureInputs.cpp core/model/src/features/inputs.rs

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-timeline.XXXXXX)
FILE=$WORK/block.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# expect_volume "log regex with one number" expected description (lines
# after the mark only)
expect_volume() {
  local volume
  volume=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/.*$1.*/\\1/p" | tail -1)
  [ -n "$volume" ] || ui_fail "$3: no volume logged"
  awk -v v="$volume" -v e="$2" 'BEGIN { exit !((v - e) ^ 2 < (1e-6 * e) ^ 2 + 1e-4) }' ||
    ui_fail "$3: volume $volume mm3, expected $2"
  echo "ok   $3: $volume mm3"
}

# expect_last "prefix" "rest" description: the last line logged since the
# mark that has the prefix ends with exactly that rest after it.
expect_last() {
  local line
  for _ in $(seq 1 30); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F -- "$1" | tail -1)
    [ "${line#*"$1"}" = "$2" ] && { echo "ok   $3"; return; }
    sleep 0.2
  done
  ui_fail "$3: last '$1' line: '$line', expected '$1$2'"
}

# The middle between two logged places, moved dx pixels: where to drop.
between() {
  local ax ay bx by
  read -r ax ay <<< "$(ui_logged_at "$1")"
  read -r bx by <<< "$(ui_logged_at "$2")"
  echo $(((ax + bx) / 2 + ${3:-0})) $(((ay + by) / 2))
}

# drag_to "from text" x y: a left drag from a logged place to a point.
drag_to() {
  local fx fy i
  read -r fx fy <<< "$(ui_logged_at "$1")"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + ($2 - fx) * i / 8)) $((fy + ($3 - fy) * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
}

# Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up: Body1, 6000 mm3; Plane1 (F3);
# Fillet1 (F4) r 1 on a vertical edge: (1 - pi/4) x 10 mm3 less; Fillet2
# (F5) r 50 fails.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 15}}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"], "radius": 1}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c3[c2,c4])|F2:side(c4[c3,c1])}"], "radius": 50}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
FILLETED=$(awk 'BEGIN { printf "%.6f", 6000 - (1 - 3.14159265358979 / 4) * 10 }')

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Fillet2 at" "the timeline is logged"

echo "--- A failed feature"
ui_expect_log "Failed features: Fillet2: " "Fillet2 failed"
ui_expect_log "Timeline cell Fillet2: failed, status ring, badge" "its cell is red with the badge (mitcad#961)"
ui_step "hover over Fillet2"             xdotool mousemove $(ui_logged_at "Timeline Fillet2")
ui_expect_log "Timeline tooltip: Fillet2: " "its tooltip has the error"
ui_expect_log "Timeline cell Fillet2: failed, hovered, status ring, outer ring, badge" "hovered: still red, with the badge, the pointer's ring outside"
ui_mark
ui_step "click the failures summary"     ui_click_logged "Failures button"
ui_expect_new "Revealed Fillet2" "the summary went to Fillet2"
# Its level on the status line and the selection card (mitcad#1040).
ui_expect_new "Status error: Fillet2: " "the status line says it as an error"
ui_expect_new "Selection card level Fillet2: error" "the selection card's line is an error"
ui_expect_new "Timeline cell Fillet2: failed, selected, " "selected: still red"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "Timeline cell Fillet2: failed, selected, " | tail -1 |
  grep -q "status ring, outer ring, badge" || ui_fail "selected Fillet2 lost its status ring or badge"
echo "ok   the selection ring outside the red one, the badge kept"
ui_mark
ui_step "right-click Fillet2"            ui_click_logged "Timeline Fillet2" 3
ui_step "choose Delete"                  ui_menu_choose "Delete"
ui_expect_new "Deleted Fillet2" "deleted without asking: nothing uses it"
ui_expect_new "Failed features: none" "nothing fails"

echo "--- Suppress"
ui_mark
ui_step "right-click Fillet1"            ui_click_logged "Timeline Fillet1" 3
ui_step "choose Suppress Features"       ui_menu_choose "Suppress Features"
ui_expect_new "Suppressed Fillet1" "suppressed"
expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 6000 "the fillet is gone"
ui_mark
ui_step "right-click Fillet1"            ui_click_logged "Timeline Fillet1" 3
ui_step "choose Unsuppress Features"     ui_menu_choose "Unsuppress Features"
ui_expect_new "Unsuppressed Fillet1" "unsuppressed"
expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" "$FILLETED" "the fillet is back"

echo "--- The history marker"
ui_mark
read -r mx my <<< "$(between "Timeline Extrude1" "Timeline Plane1")"
ui_step "drag the marker after Extrude1" drag_to "Timeline marker" "$mx" "$my"
ui_expect_new "Marker at 2 of 4" "the marker after Extrude1"
expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 6000 "rolled back before the fillet"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Move Timeline Marker" "the drag is one undo step"
ui_mark
ui_step "undo again (Ctrl+Z)"            ui_key ctrl+z
ui_expect_new "Undo: Unsuppress Fillet1" "the step before the drag"
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_mark
ui_step "step back"                      ui_click_logged "Timeline button back"
ui_expect_new "Marker at 3 of 4" "one step back"
ui_mark
ui_step "move to the end"                ui_click_logged "Timeline button end"
ui_expect_new "Marker at 4 of 4" "at the end"
ui_mark
ui_step "right-click Extrude1"           ui_click_logged "Timeline Extrude1" 3
ui_step "Roll Timeline Marker Here"       ui_menu_choose "Roll Timeline Marker Here"
ui_expect_new "Marker at 2 of 4" "rolled to Extrude1"
ui_step "move to the end"                ui_click_logged "Timeline button end"

echo "--- Reorder by dragging"
ui_mark
read -r gx gy <<< "$(ui_logged_at "Timeline Sketch1")"
ui_step "drag Plane1 before Sketch1"     drag_to "Timeline Plane1" $((gx - 18)) "$gy"
ui_expect_new "Moved Plane1 to 0 in the timeline" "Plane1 first"
ui_expect_new "Timeline Plane1 at" "the timeline redrawn"
ui_mark
read -r gx gy <<< "$(ui_logged_at "Timeline Plane1")"
ui_step "drag Fillet1 to the start"      drag_to "Timeline Fillet1" $((gx - 18)) "$gy"
ui_expect_new "Move of Fillet1 refused: Fillet1 cannot move there" "the fillet cannot go before its body"
grep -q "Moved Fillet1" "$UI_LOG" && ui_fail "Fillet1 moved"
echo "ok   nothing moved"

echo "--- Rename, select, edit"
ui_mark
ui_step "right-click Plane1"             ui_click_logged "Timeline Plane1" 3
ui_step "choose Rename"                  ui_menu_choose "Rename"
ui_expect_new "Renaming Plane1 in the timeline" "renaming in place"
ui_step "type Datum, Enter"              xdotool type --delay 40 "Datum"
ui_key Return
ui_expect_new "Renamed Plane1 to Datum" "Plane1 is Datum"
ui_mark
ui_step "click Extrude1"                 ui_click_logged "Timeline Extrude1"
ui_expect_new "Selected: 1 body [body F2.b0]" "its body selected in the view"
ui_expect_new "Browser selected: Root/Bodies/Body1" "and in the browser"
ui_mark
ui_step "right-click Datum"              ui_click_logged "Timeline Datum" 3
ui_step "choose Find in Browser"         ui_menu_choose "Find in Browser"
ui_expect_new "Browser selected: Root/Construction/Datum" "Find in Browser"
ui_mark
ui_step "double-click Extrude1"          ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Editing F2 with Extrude" "editing Extrude1"
ui_step "type 20"                        ui_type_in "Panel Extrude input distance" "20"
ui_expect_new "Preview Extrude: ok" "previewed"
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Edited F2" "edited"
expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk -v f="$FILLETED" 'BEGIN { printf "%.6f", 2 * f }')" "twice as high"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Delete with dependents"
ui_mark
ui_step "right-click Sketch1"            ui_click_logged "Timeline Sketch1" 3
ui_step "choose Delete"                  ui_menu_choose "Delete"
ui_expect_new "Delete Sketch1: also Extrude1, Fillet1?" "the dialog lists the dependents"
ui_focus_dialog '^Delete$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_focus_main
ui_expect_new "Delete Sketch1 cancelled" "cancelled"
ui_mark
ui_step "right-click Sketch1"            ui_click_logged "Timeline Sketch1" 3
ui_step "choose Delete"                  ui_menu_choose "Delete"
ui_focus_dialog '^Delete$'
ui_step "Delete All (Enter)"             ui_key Return
ui_focus_main
ui_expect_new "Deleted Sketch1, Extrude1, Fillet1" "deleted with its dependents"
ui_expect_new "Removed body Body1 (F2.b0)" "the body is gone"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Delete Sketch1" "one undo step"
ui_expect_new "Timeline Fillet1 at" "the features are back"
grep -q "Recompute failed: Fillet1" "$UI_LOG" && ui_fail "Fillet1 failed"
grep -q "Feature warnings: [^n]" "$UI_LOG" && ui_fail "the block's features have warnings"

echo "--- Timeline groups (P9)"
ui_mark
ui_step "click Sketch1"                  ui_click_logged "Timeline Sketch1"
ui_step "Shift+click Fillet1"            xdotool keydown shift mousemove $(ui_logged_at "Timeline Fillet1") click 1 keyup shift
ui_expect_new "Timeline selected: F1, F2, F4" "a run of three features selected"
ui_mark
ui_step "right-click Extrude1"           ui_click_logged "Timeline Extrude1" 3
ui_step "choose Create Group"            ui_menu_choose "Create Group"
ui_expect_new "Grouped Sketch1, Extrude1, Fillet1 as Group1" "grouped"
ui_expect_new "Timeline group Group1 at" "the group's band"
ui_mark
ui_step "click the band"                 ui_click_logged "Timeline group Group1"
ui_expect_new "Timeline group Group1 collapsed" "folded into one cell"
ui_expect_new "Timeline group Group1 at" "the folded cell"
# In the places logged after the fold: the strip may log its places between
# the mark and the click too (mitcad#7138).
ui_sync
grep -q "^Timeline Extrude1 at" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed '1,/^Timeline group Group1 collapsed$/d') &&
  ui_fail "Extrude1 still shown"
echo "ok   its features are not shown"
ui_mark
ui_step "double-click the folder"        ui_double_click_logged "Timeline group Group1"
ui_expect_new "Timeline group Group1 expanded" "open again"
ui_expect_new "Timeline Extrude1 at" "its features are back"
ui_mark
ui_step "right-click the band"           ui_click_logged "Timeline group Group1" 3
ui_step "choose Rename Group"            ui_menu_choose "Rename Group"
ui_focus_dialog '^Rename Group$'
ui_step "type Body, Enter"               ui_key ctrl+a
xdotool type --delay 40 "Body"
ui_key Return
ui_focus_main
ui_expect_new "Renamed group Group1 to Body" "renamed"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
groups=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["groups"])' "$FILE")
[ "$groups" = "[{'name': 'Body', 'features': ['F1', 'F2', 'F4']}]" ] || ui_fail "groups in the file: $groups"
echo "ok   the group is saved"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Rename Group1 to Body" "the rename is an undo step"
ui_stop_app

echo "--- A warning (P9)"
# A plane at 90 radians (Tilted, an angle typed as a number of more than
# one turn, mitcad#714) succeeds with a warning: its presentation on every
# surface (mitcad#1040). The rib turned by 90 radians (Turned) warns too,
# so that the Warnings badge has a menu of two. A rib 2 mm wide with a full
# round on all four top edges builds at its size (the OCCT port's patch
# 1655): no status. A frustum under a spherical cap of radius 10 about its
# foot's centre (a cone 12 high, its side falling 1 in 5, through the cap's
# rim at radius 5 and z = sqrt 75, intersected with the ball), its rim
# rounded by (15 + sqrt 75) / (sqrt 26 - 1) (Dome): the ball's centre is on
# the axis and it touches the cap at its pole only, which OCCT cannot build
# with a cone (a flat top or a cylinder rounded so is built at its size
# since port patch 2582, mitcad#2582 and mitcad#2666), so the fillet is
# built 0.1 % smaller (tools/cli/tests/p9_warnings.json, the same frustum
# raised by 10 - sqrt 75), which leaves a disc on the cap that cannot be
# taken away: a warning that says so (mitcad#1783). A boss 10 across cut in half, its arc edge bevelled by 5
# (Cone): built 0.1 % smaller too, its sliver along the flat side taken
# away, which is information, not a warning (mitcad#1106). 60 planes after
# them make the timeline longer than the window, for the wheel (mitcad#826).
{
  cat << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 2, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F2:side(c1[c4,c2])}",
              "E{F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F2:side(c2[c1,c3])}",
              "E{F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F2:side(c3[c2,c4])}",
              "E{F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F2:side(c4[c3,c1])}"], "radius": 1}},
  {"cmd": "add_feature", "name": "Tilted", "def": {"type": "construction_plane",
    "definition": {"type": "angle", "line": "z", "angle": 90, "plane": "xz"}}},
  {"cmd": "add_feature", "name": "Turned", "def": {"type": "move", "bodies": ["F2.b0"],
    "transform": {"type": "rotate", "axis": "z", "angle": 90}}},
  {"cmd": "add_feature", "def": {"type": "cone", "plane": {"type": "origin", "plane": "xy"},
    "center": [20, 0], "radius": 6.732050807568878, "top_radius": 4.332050807568877, "height": 12,
    "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": {"type": "origin", "plane": "xy"},
    "center": [20, 0], "diameter": 20, "operation": "intersect", "participants": ["F6.b0"]}},
  {"cmd": "add_feature", "name": "Dome", "def": {"type": "fillet", "body": "F6.b0",
    "edges": ["E{F6:side0|F7:side0}"], "radius": 5.772174042935017}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F9", "center": [40, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F9", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [40, -10], "width": 10, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F11", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "cut"}},
  {"cmd": "add_feature", "name": "Cone", "def": {"type": "chamfer", "body": "F10.b0",
    "edges": ["E{F10:end(r{c1})|F10:side(c1)}"], "size": {"type": "equal_distance", "distance": 5}}}
EOF
  for i in $(seq 1 60); do
    printf ',\n  {"cmd": "add_feature", "def": {"type": "construction_plane",'
    printf ' "definition": {"type": "offset", "plane": "xy", "distance": %d}}}' "$((20 + i))"
  done
  printf '\n]\n'
} > "$WORK/rib.json"
"$CLI" run "$WORK/rib.json" --save "$WORK/rib.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
TURN='Tilted angle: 90 is read as radians (5156.6°); write "90 deg" for degrees'
ui_start_app --open "$WORK/rib.mitcad"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Feature warnings: Tilted: $TURN; Turned: Turned angle: 90 is read as radians" \
  "Tilted and Turned succeeded with a warning, the only ones"
ui_expect_log "Timeline cell Tilted: warning, status ring, badge" "its cell is yellow with the badge (mitcad#961)"
grep -q "Failed features: .*Dome" "$UI_LOG" && ui_fail "Dome failed"
ui_expect_log "; Dome: the fillet is built 0.1 % smaller than asked and leaves a sliver" \
  "Dome, built 0.1 % smaller with a sliver left, has a warning that says so (mitcad#1783)"
ui_expect_log "Timeline cell Dome: warning, status ring, badge" "its cell is yellow with the badge"
grep -q "Failed features: .*Cone" "$UI_LOG" && ui_fail "Cone failed"
grep -q "Feature warnings: .*Cone" "$UI_LOG" && ui_fail "Cone has a warning"
ui_expect_log "Timeline cell Cone: info, badge" \
  "Cone, built 0.1 % smaller, is information: its badge, not yellow (mitcad#1106)"
grep -q "Failed features: .*Fillet1" "$UI_LOG" && ui_fail "Fillet1 failed"
grep -q "Timeline cell Fillet1:" "$UI_LOG" && ui_fail "Fillet1, the rib's full round built at its size, has a status"
echo "ok   Fillet1, the rib's full round, is built at its size: no status"
ui_expect_log "Timeline Tilted at" "the timeline is logged"
ui_step "hover over Tilted"              xdotool mousemove $(ui_logged_at "Timeline Tilted")
# (The tooltip's log keeps its HTML escapes: up to the quotes.)
ui_expect_log "Timeline tooltip: Tilted: Warning: ${TURN%%\"*}" \
  "its tooltip has the warning, with its word (mitcad#1040)"
ui_step "hover over Dome"                xdotool mousemove $(ui_logged_at "Timeline Dome")
ui_expect_log "Timeline tooltip: Dome: Warning: the fillet is built 0.1 % smaller than asked and leaves a sliver" \
  "Dome's tooltip has the warning in words, with its word (mitcad#1783)"
ui_step "hover over Cone"                xdotool mousemove $(ui_logged_at "Timeline Cone")
ui_expect_log "Timeline tooltip: Cone: the chamfer is built 0.1 % smaller" \
  "Cone's tooltip tells it, without the warning's word (mitcad#1106)"
grep -q "Timeline tooltip: Cone: Warning" "$UI_LOG" && ui_fail "Cone's tooltip is a warning"
# One level per surface (mitcad#1040): the warning stays a warning in the
# Browser, the selection card, the status line and the command panel's box.
ui_expect_log "/Tilted: warning" "the warned plane's Browser row has the warning level"
ui_mark
ui_step "click the warnings badge"       ui_click_logged "Warnings button"
ui_expect_new "Context menu: Tilted: $TURN | Turned: Turned angle: 90 is read as radians" \
  "the badge lists the plane and the move"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Context menu: " | tail -1 | grep -qF "Dome: the fillet is built" ||
  ui_fail "the warnings badge does not list Dome"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Context menu: " | tail -1 | grep -qF "Cone" &&
  ui_fail "the warnings badge lists Cone"
ui_step "choose Tilted"                  ui_menu_choose "Tilted: $TURN"
ui_expect_new "Revealed Tilted" "revealed"
ui_expect_new "Status warning: Tilted: $TURN" "the status line says it as a warning, not red"
ui_expect_new "Selection card level Tilted: warning" "the selection card's line is a warning"
ui_step "Esc"                            ui_key Escape
ui_mark
ui_step "double-click Tilted"            ui_double_click_logged "Timeline Tilted"
ui_expect_new "Editing F4 with Plane at Angle" "editing Tilted"
ui_expect_new "Preview Plane at Angle: ok, warning: $TURN" "the panel tells" 30
ui_expect_new "Panel Plane at Angle message box: warning: $TURN" \
  "in the panel's warning box (mitcad#1040)"
[ -n "$SHOT" ] && ui_capture "${SHOT%.png}-warning-panel.png"
ui_step "cancel (Esc)"                   ui_key Escape
ui_wait_idle
ui_mark
ui_step "double-click Dome"              ui_double_click_logged "Timeline Dome"
ui_expect_new "Editing F8 with Fillet" "editing Dome"
ui_expect_new "Preview Fillet: ok, warning: the fillet is built 0.1 % smaller than asked and leaves a sliver" \
  "its preview tells the warning (mitcad#1783)" 30
ui_expect_new "Panel Fillet message box: warning: the fillet is built 0.1 % smaller" \
  "in the panel's warning box"
ui_step "cancel (Esc)"                   ui_key Escape
ui_wait_idle
ui_mark
ui_step "double-click Cone"              ui_double_click_logged "Timeline Cone"
ui_expect_new "Editing F13 with Chamfer" "editing Cone"
ui_expect_new "Preview Chamfer: ok, info: the chamfer is built 0.1 % smaller" \
  "its preview tells the info, no warning (mitcad#1106)" 30
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Panel Chamfer message box: warning" &&
  ui_fail "Cone's panel has a warning box"
ui_step "cancel (Esc)"                   ui_key Escape

echo "--- The wheel scrolls the timeline (mitcad#826)"
# wheel_strip up|down notches: turns the wheel over the strip, where Plane2
# was before it scrolled (the first of the 60 planes: Tilted, mitcad#1040,
# is the design's first plane, so there is no Plane1); prints the value and
# the maximum of the last "Timeline wheel: scrolled to V of M" since the
# mark.
wheel_strip() {
  xdotool mousemove "$wheel_x" "$wheel_y" click --repeat "$2" --delay 20 "$([ "$1" = up ] && echo 4 || echo 5)"
  ui_sync > /dev/null
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Timeline wheel: scrolled to " | tail -1 |
    sed -n 's/.* to \([0-9]*\) of \([0-9]*\)$/\1 \2/p'
}
ui_wait_idle
read -r wheel_x wheel_y <<< "$(ui_logged_at "Timeline Plane2")"
ui_mark
read -r value maximum <<< "$(wheel_strip down 3)"
[ -n "$maximum" ] && [ "$maximum" -gt 0 ] ||
  ui_fail "the wheel did not scroll the timeline (scrolled to '$value' of '$maximum')"
[ "$value" -gt 0 ] && [ "$value" -lt "$maximum" ] || ui_fail "three notches down scrolled to $value of $maximum"
echo "ok   three notches down scrolled it to the right, to $value of $maximum"
ui_mark
read -r value maximum <<< "$(wheel_strip down 100)"
[ "$value" = "$maximum" ] || ui_fail "100 notches down scrolled to $value of $maximum, not to the end"
echo "ok   down to the end ($value) and it stops there"
ui_mark
read -r value maximum <<< "$(wheel_strip up 120)"
[ "$value" = 0 ] || ui_fail "120 notches up scrolled to $value of $maximum, not to the start"
echo "ok   up to the start and it stops there"
ui_stop_app

echo "--- The faces features made (mitcad#28)"
# Sketch1 (F1), Extrude1 (F2): the block; Fillet1 (F3) rounds one vertical
# edge, Chamfer1 (F4) bevels another: one face each.
cat > "$WORK/faces.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
    "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"], "radius": 2}},
  {"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0",
    "edges": ["E{F2:side(c3[c2,c4])|F2:side(c4[c3,c1])}"],
    "size": {"type": "equal_distance", "distance": 2}}}
]
EOF
"$CLI" run "$WORK/faces.json" --save "$WORK/faces.mitcad" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
ui_start_app --open "$WORK/faces.mitcad"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Chamfer1 at" "the timeline is logged"
ui_mark
ui_step "click Fillet1"                  ui_click_logged "Timeline Fillet1"
expect_last "Selected: " "1 feature [feature F3]" "the fillet is selected"
expect_last "Feature faces highlighted: " "F3 1" "its rounded face is highlighted"
expect_last "Feature inputs highlighted: " "Fillet1 edges 1" "and its rounded edge where it was"
ui_mark
ui_step "Esc"                            ui_key Escape
expect_last "Selected: " "nothing" "Esc clears the selection"
expect_last "Feature faces highlighted: " "none" "and the highlight"
expect_last "Feature inputs highlighted: " "none" "and the edge"
ui_mark
ui_step "click Extrude1"                 ui_click_logged "Timeline Extrude1"
expect_last "Selected: " "1 body [body F2.b0]" "Extrude1 selects its body, as before"
ui_mark
ui_step "Shift+click Chamfer1"           xdotool keydown shift mousemove $(ui_logged_at "Timeline Chamfer1") click 1 keyup shift
ui_expect_new "Timeline selected: F2, F3, F4" "a run of three features"
expect_last "Selected: " "1 body, 2 features [body F2.b0; feature F3; feature F4]" "each feature of the run selected"
expect_last "Feature faces highlighted: " "F3 1, F4 1" "the fillet's and the chamfer's faces highlighted"
expect_last "Feature inputs highlighted: " "Fillet1 edges 1, Chamfer1 edges 1" "and their edges where they were"
ui_mark
# Below and left of the block, clear of the Browser card over the view's
# left side in the default layout and of the navigation bar (mitcad#5991).
ui_step "click beside the block"         ui_view_click 25 80
expect_last "Selected: " "nothing" "a click in the view clears it"
expect_last "Feature faces highlighted: " "none" "and the highlight"
expect_last "Timeline selected: " "nothing" "and the run in the timeline (mitcad#7409)"
ui_mark
ui_step "right-click Fillet1"            ui_click_logged "Timeline Fillet1" 3
ui_expect_new "Context menu: Edit Feature | " "the menu of Fillet1 alone"
ui_step "Roll Timeline Marker Here"       ui_menu_choose "Roll Timeline Marker Here"
ui_expect_new "Marker at 3 of 4" "the marker before Chamfer1"
ui_mark
ui_step "click Extrude1"                 ui_click_logged "Timeline Extrude1"
ui_step "Shift+click Chamfer1"           xdotool keydown shift mousemove $(ui_logged_at "Timeline Chamfer1") click 1 keyup shift
ui_expect_new "Timeline selected: F2, F3, F4" "the same run"
expect_last "Selected: " "1 body, 1 feature [body F2.b0; feature F3]" "the rolled-back chamfer left out"
expect_last "Feature faces highlighted: " "F3 1" "only the fillet's face highlighted"
ui_step "move to the end"                ui_click_logged "Timeline button end"
# The run F2..F4 is still selected, and Suppress Features takes the
# selection its feature is in (GitHub mitcad/Mitcad#600, mitcad#2314):
# Chamfer1 alone is selected first.
ui_mark
ui_step "click Chamfer1 alone"           ui_click_logged "Timeline Chamfer1"
expect_last "Selected: " "1 feature [feature F4]" "only Chamfer1 selected"
ui_mark
ui_step "right-click Chamfer1"           ui_click_logged "Timeline Chamfer1" 3
ui_step "choose Suppress Features"       ui_menu_choose "Suppress Features"
ui_expect_new "Suppressed Chamfer1" "Chamfer1 suppressed"
# Chamfer1 is still the timeline's selection, and its suppression already
# took the highlight away; the selection and the highlight are logged only
# when they change. Fillet1 first (a selection and a face highlighted), so
# that the click on the suppressed chamfer changes both again.
ui_mark
ui_step "click Fillet1"                  ui_click_logged "Timeline Fillet1"
expect_last "Selected: " "1 feature [feature F3]" "Fillet1 is selected"
expect_last "Feature faces highlighted: " "F3 1" "its rounded face is highlighted"
ui_mark
ui_step "click Chamfer1"                 ui_click_logged "Timeline Chamfer1"
expect_last "Selected: " "nothing" "the suppressed chamfer selects nothing"
expect_last "Feature faces highlighted: " "none" "and highlights nothing"
grep -q "Recompute failed\|Failed features: [^n]" "$UI_LOG" && ui_fail "a feature failed"
echo "ok   no error"

ui_finish "UI timeline test"
