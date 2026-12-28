#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindow.cpp app/MainWindowMake.cpp app/view/HitPoints.cpp
# check-all sources: app/MainWindowMeasurements.cpp app/framework/CommandSession.cpp core/model-api/src/annotations.rs
# A leader annotation started from the 3D view's context menu points its
# arrow where the face was clicked (mitcad#3410, GitHub mitcad/Mitcad#1152),
# on a design mitcad-cli makes: a loft between two circles that are not on
# one axis (a free-form side face, with no plane, axis or circle of its own
# to point at) in the root, and the same in the component Shell, placed
# turned by 90 degrees and moved; the construction planes the second
# sections lie on and the sketches hidden (a plane shown at the loft's top
# covers its faces in the view, and a click there picks the plane or an
# edge, not a face):
#   - The reported route: the root's free-form face right-clicked (it is
#     selected so), Make › Note, the text typed: the preview is drawn, its
#     arrow where the face was right-clicked; Add puts the note's arrow
#     where the preview's was.
#   - The same on the turned occurrence: the arrow where its face was
#     right-clicked (the point in the component's coordinates, placed by
#     the occurrence).
#   - A face selected by a left click, right-clicked elsewhere on it: its
#     left click's point kept, the arrow there; the face clicked again in
#     the Note panel moves the arrow to the new click, the pick and the
#     text kept (Preview not asking for the text again); Add where the
#     preview was.
#   - Datum Label, Feature Control Frame, Material Note and Process Note
#     from the right-clicked free-form face: previewed and added (Hole
#     Callout needs a hole: tools/ui-make-tab-test.sh).
#   - Unchanged: the body selected whole in the Browser, right-clicked on
#     its face, stays the selection (mitcad#735), no point filled.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-note-hit-point-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-note-hit-point.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 30},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
  {"cmd": "sketch.create", "plane": "F2"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [10, 4], "diameter": 14},
  {"cmd": "add_feature", "def": {"type": "loft", "sections": [
    {"type": "profile", "sketch": "F1", "region": "r{c1}"},
    {"type": "profile", "sketch": "F3", "region": "r{c1}"}], "operation": "new_body"}},
  {"cmd": "create_component", "name": "Shell", "transform": [[0, -1, 0, 70], [1, 0, 0, 0], [0, 0, 1, 0]]},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 30},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
  {"cmd": "sketch.create", "plane": "F6"},
  {"cmd": "sketch.add_circle", "sketch": "F7", "center": [10, 4], "diameter": 14},
  {"cmd": "add_feature", "def": {"type": "loft", "sections": [
    {"type": "profile", "sketch": "F5", "region": "r{c1}"},
    {"type": "profile", "sketch": "F7", "region": "r{c1}"}], "operation": "new_body"}},
  {"cmd": "set_feature_visible", "uid": "F5", "visible": false},
  {"cmd": "set_feature_visible", "uid": "F6", "visible": false},
  {"cmd": "set_feature_visible", "uid": "F7", "visible": false},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "set_feature_visible", "uid": "F1", "visible": false},
  {"cmd": "set_feature_visible", "uid": "F2", "visible": false},
  {"cmd": "set_feature_visible", "uid": "F3", "visible": false}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/model.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ROOT_FACE="face F4.b0/F4:side("
OCC_FACE="occurrence face F8.b0/F8:side("

# near "x y" "x y" pixels: whether two screen points are that close.
near() {
  local ax ay bx by
  read -r ax ay <<< "$1"
  read -r bx by <<< "$2"
  local dx=$((ax - bx)) dy=$((ay - by))
  [ $((dx * dx + dy * dy)) -le $(($3 * $3)) ]
}

# expect_near "x y" "x y" what [pixels]: the arrow at the place, within
# that many pixels (2 for preview and Add: the same anchor drawn twice).
# Against a click the default is 7: the view picks with a tolerance (kPickTolerance, 4 px,
# added to the face's sensitivity), and OCCT's hit point is on the face's
# triangle nearest the eye within that box, a few pixels from the clicked
# pixel where the face curves toward the viewer (3 px each way on the
# loft's side), for a left click as for a right one.
expect_near() {
  near "$1" "$2" "${4:-7}" || ui_fail "$3: at $1, not at $2"
  echo "ok   $3 ($1)"
}

# offset "x y" dx dy: a screen point moved.
offset() {
  local x y
  read -r x y <<< "$1"
  echo $((x + $2)) $((y + $3))
}

# add_note: Add Annotation…'s Add from its Text box, a box of several lines
# (mitcad#6044) where Enter starts a new line: the box clicked (the
# keyboard there, also after a click in the view), Ctrl+Enter.
add_note() {
  ui_click_logged "Panel Add Annotation… input text"
  ui_sync
  ui_key ctrl+Return
}

# make_choose "entry": the context menu just opened, Make › entry (or Make ›
# More › entry).
make_choose() {
  ui_sync
  if grep -F "Context menu Make: " "$UI_LOG" | tail -1 | grep -qF "$1"; then
    ui_menu_choose "Make" "$1"
  else
    ui_menu_choose "Make" "More" "$1"
  fi
}

# no_new "text" what: the text not in the log since the mark.
no_new() {
  ui_sync
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: $(grep -F -- "$1" "$UI_LOG" | tail -1)"
  echo "ok   $2"
}

# right_click "x y": a right click there, its context menu logged.
right_click() {
  ui_mark
  ui_step "right-click at $1"              xdotool mousemove $1 click 3
  ui_expect_new "Context menu: " "the context menu at $1"
}

# undo_note: the note added taken back (Ctrl+Z), nothing drawn, the
# selection cleared.
undo_note() {
  ui_mark
  ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
  ui_expect_new "Annotations drawn: none" "the annotation taken back"
  ui_step "clear the selection (Esc)"      ui_key Escape
}

ui_start_display
ui_icons_only
ui_start_app --open "$WORK/model.mitcad" --no-native-dialogs --chrome=floating
ui_expect_log "Opened $WORK/model.mitcad" "the design opened"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown"

echo "--- Where the free-form faces are"
# The faces' pick places are logged while a command's input takes faces:
# Note started and cancelled.
ui_mark
ui_step "Note"                             ui_click_logged "Ribbon button make.note"
ui_expect_new "Command Add Annotation… started" "Note started"
ui_expect_new "Pick $ROOT_FACE" "the root's free-form face placed"
ui_expect_new "Pick $OCC_FACE" "the occurrence's free-form face placed"
ROOT_AT=$(ui_pick_at "$ROOT_FACE")
OCC_AT=$(ui_pick_at "$OCC_FACE")
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Add Annotation… cancelled" "cancelled"

echo "--- The reported route: the face right-clicked, Make › Note"
right_click "$ROOT_AT"
ui_expect_new "Selected: 1 face [face F4:side(" "the free-form face selected by the right click"
ui_mark
ui_step "Make › Add Annotation…"           make_choose "Add Annotation…"
ui_expect_new "Command Add Annotation… started" "Note from the context menu"
ui_mark
ui_type_in "Panel Add Annotation… input text" "Deburr"
ui_expect_new "Annotation preview drawn: Note1 = Deburr" "the note previewed on the right-clicked face"
ui_expect_new "Annotation preview point Note1 at" "its arrow placed"
no_new "Preview Add Annotation…: failed" "no failure: the pick has its point"
PREVIEW=$(ui_logged_at "Annotation preview point Note1")
expect_near "$PREVIEW" "$ROOT_AT" "the preview's arrow where the face was right-clicked"
ui_mark
ui_step "add (Ctrl+Enter)"                 add_note
ui_expect_new "Annotation kept: Note1" "the note added"
ui_expect_new "Annotation point Note1 at" "its arrow placed"
expect_near "$(ui_logged_at "Annotation point Note1")" "$PREVIEW" "the note's arrow where the preview's was" 2
[ -n "$SHOT" ] && ui_capture "$SHOT"
undo_note

echo "--- On the turned occurrence"
right_click "$OCC_AT"
ui_expect_new "Selected: 1 face [face F8:side(c1) of F8.b0 in " "the occurrence's face selected by the right click"
ui_mark
ui_step "Make › Add Annotation…"           make_choose "Add Annotation…"
ui_expect_new "Command Add Annotation… started" "Note from the context menu"
ui_mark
ui_type_in "Panel Add Annotation… input text" "Deburr"
ui_expect_new "Annotation preview drawn: Note1 = Deburr" "the note previewed on the occurrence's face"
ui_expect_new "Annotation preview point Note1 at" "its arrow placed"
no_new "Preview Add Annotation…: failed" "no failure on the occurrence"
PREVIEW=$(ui_logged_at "Annotation preview point Note1")
expect_near "$PREVIEW" "$OCC_AT" "the preview's arrow where the occurrence's face was right-clicked"
ui_mark
ui_step "add (Ctrl+Enter)"                 add_note
ui_expect_new "Annotation kept: Note1" "the note added on the occurrence"
ui_expect_new "Annotation point Note1 at" "its arrow placed"
expect_near "$(ui_logged_at "Annotation point Note1")" "$PREVIEW" "the note's arrow where the preview's was" 2
undo_note

echo "--- A left click's point kept; the face clicked again in the panel"
# 17 px away, more than twice the click's tolerance, so that the two
# points are told apart; down and to the right, toward the loft's wider
# bottom, so still on its side face.
ELSEWHERE=$(offset "$ROOT_AT" 14 10)
ui_mark
ui_step "click the face"                   xdotool mousemove $ROOT_AT click 1
ui_expect_new "Selected: 1 face [face F4:side(" "the face selected by a left click"
right_click "$ELSEWHERE"
no_new "Selected: " "the selection kept by the right click on the same face"
no_new "Right click hit point filled: " "its point kept"
ui_mark
ui_step "Make › Add Annotation…"           make_choose "Add Annotation…"
ui_expect_new "Command Add Annotation… started" "Note from the context menu"
ui_mark
ui_type_in "Panel Add Annotation… input text" "Deburr"
ui_expect_new "Annotation preview point Note1 at" "the note previewed"
expect_near "$(ui_logged_at "Annotation preview point Note1")" "$ROOT_AT" "the arrow at the left click's point"
ui_mark
ui_step "click the face again"             xdotool mousemove $ELSEWHERE click 1
ui_expect_new "Leader pick face F4:side(" "the pick's point taken from the new click"
ui_expect_new "Add Annotation… Pick: 1 face" "the face still picked"
ui_expect_new "Annotation preview point Note1 at" "previewed again"
no_new "Preview Add Annotation…: not built" "the text kept"
PREVIEW=$(ui_logged_at "Annotation preview point Note1")
expect_near "$PREVIEW" "$ELSEWHERE" "the arrow moved to the new click"
ui_mark
ui_step "add (Ctrl+Enter)"                 add_note
ui_expect_new "Annotation kept: Note1" "the note added"
ui_expect_new "Annotation point Note1 at" "its arrow placed"
expect_near "$(ui_logged_at "Annotation point Note1")" "$PREVIEW" "the note's arrow where the preview's was" 2
undo_note

echo "--- The other leaders from the right-clicked face"
# leader_from_menu "Command" "kept name": the free-form face right-clicked,
# Make › Command, previewed without a failure; Add, then Undo (nothing
# drawn over the face for the next right click).
leader_from_menu() {
  right_click "$ROOT_AT"
  ui_mark
  ui_step "Make › $1"                      make_choose "$1"
  ui_expect_new "Command $1 started" "$1 from the context menu"
  if [ "$1" = "Feature Control Frame" ]; then
    ui_expect_new "Panel Feature Control Frame action tolerance.0 at" "Tolerance… placed"
    ui_step "Tolerance…"                   ui_click_logged "Panel Feature Control Frame action tolerance.0"
    ui_expect_new "Feature Control Frame dialog opened: " "the frame's dialog"
    ui_focus_dialog '^Feature Control Frame$'
    ui_step "OK (Enter)"                   ui_key Return
    ui_focus_main
    ui_expect_new "Feature Control Frame tolerance chosen: " "its tolerance chosen"
  fi
  ui_expect_new "Preview $1: ok" "$1 previewed on the free-form face"
  no_new "Preview $1: failed" "no failure in $1"
  ui_mark
  ui_step "add (Enter)"                    ui_key Return
  ui_expect_new "Annotation kept: $2" "$2 added"
  undo_note
}
leader_from_menu "Datum Label" "DatumA"
leader_from_menu "Feature Control Frame" "Frame1"
leader_from_menu "Material Note" "Material1"
leader_from_menu "Process Note" "ProcessNote1"

echo "--- Unchanged: the body selected whole"
ui_mark
ui_step "select Body1 in the Browser"      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Selected: 1 body" "the body selected whole"
right_click "$ROOT_AT"
no_new "Selected: " "the body stays the selection (mitcad#735)"
no_new "Right click hit point filled: " "no point given to the body"
ui_step "close the menu (Esc)"             ui_key Escape

ui_finish "a leader's point from a right click and a repick"
