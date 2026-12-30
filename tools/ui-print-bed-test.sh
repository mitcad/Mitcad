#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowContextMenu.cpp app/MainWindow.cpp app/files/MainWindowPrint.cpp
# check-all sources: app/commands/InspectCommands.cpp app/browser core/model/src/document/print_bed.rs
# check-all sources: core/model/src/exchange core/model-leaves/src/exchange core/3mf tools/cli
# check-all sources: app/files/Print3d.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp
# A body's print bed face (mitcad#731) through the real UI, on a 40 x 20 x
# 10 box (Plate, F1.b0) that mitcad-cli makes, with a fake slicer (a script
# that writes the arguments it was started with, so no slicer runs):
#   1. The context menu on the box's top offers Set as Print Bed Face (and
#      no Clear); it sets the face, one undo step, and the saved file keeps
#      it with the body.
#   2. The context menu on a side shows the top as the print bed face while
#      it is open, and offers Set (another face would replace it).
#   3. The context menu on the top offers Clear Print Bed Face; it clears
#      the face, and Undo brings it back.
#   4. 3D Print to a 3MF file turns the box over onto its top, its lowest
#      point on the bed and centred on the 256 mm plate: the log's
#      transform after the design's placement.
#   5. Print Analysis starts with the top as its bed face.
#   6. A design whose stored face is gone: 3D Print counts it among the
#      warnings of the last line and names it in that line's details
#      (mitcad#4397), and lays the box on its bottom by the automatic
#      orientation (mitcad#1109), centred on the plate. A side's menu
#      offers Clear Print Bed Face (beside Set); cleared, 3D Print warns
#      no more.
#   7. A box made a surface body (its bottom unstitched) that keeps its
#      print bed face (mitcad#737): the menus of its top and of a side
#      offer Clear Print Bed Face only, show no bed face, and Clear clears
#      it; then the top's menu offers neither, and the status line says
#      why the surface body has no print bed face (mitcad#1182).
#   8. Send to Slicer's Bed Face (mitcad#1109) on a box without a print
#      bed face: choosing the body fills it with the automatic
#      orientation's face (its bottom), highlighted in the bed face's
#      green while the panel is open, the body's own highlight kept;
#      picking the top in Bed Face stores it as the body's print bed face
#      (one undo step), the highlight follows, and Send turns the box onto
#      it. The active row names the face in use and the status bar confirms
#      a new pick and a repeat (mitcad#4892).
#   9. Bed Face refuses the curved face of a sphere (mitcad#4892).
#  10. The bed plan in the background (mitcad#1121), made slow
#      (MITCAD_TEST_JOB_SLEEP_MS="bed plan=2500"): the panel opens at once,
#      Bed Face says Planning…, Enter typed while the plan runs sends as
#      soon as it is done (one log line says it waited), and no progress
#      dialog shows meanwhile.
# Sections 1 to 9 share one window, each design opened in place of the one
# before (Ctrl+O); 10 has a start of its own for its slowed job.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-bed-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-print-bed.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/plate.mitcad
GONE=$WORK/gone.mitcad
SURFACE=$WORK/surface.mitcad
FRESH=$WORK/fresh.mitcad
# The app's temporary folder, where the files for the slicer go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR"
ARGS=$WORK/slicer-args.txt

# The fake slicer: one line per argument.
cat > "$WORK/fake-slicer.sh" << EOF
#!/bin/sh
printf '%s\n' "\$@" > "$ARGS.part"
mv "$ARGS.part" "$ARGS"
EOF
chmod +x "$WORK/fake-slicer.sh"
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[print]\nslicerName=Fake slicer\nslicerProgram=%s\nformat=3mf\n' "$WORK/fake-slicer.sh" \
  > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
# Open replaces the window's design (mitcad#1172).
ui_open_in_current_window

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Plate"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The box with its top as the print bed face, then its bottom unstitched:
# Plate (F1.b0) is a surface body of the other five faces that keeps the
# face (mitcad#737).
cat > "$WORK/surface.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "set_print_bed_face", "uid": "F1.b0", "face": "F1:top"},
  {"cmd": "add_feature", "def": {"type": "unstitch", "body": "F1.b0", "faces": ["F1:bottom"]}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Plate"}
]
EOF
"$CLI" run "$WORK/surface.json" --save "$SURFACE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli surface"; }
[ "$(jq -c '.bodies[] | select(.uid == "F1.b0") | .print_bed_face' "$SURFACE")" = '"F1:top"' ] ||
  ui_fail "the surface body has no print bed face in $SURFACE"

# expect_file file filter expected description: a jq filter on a design file.
expect_file() {
  local actual
  actual=$(jq -c "$2" "$1") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# The last "Context menu: ..." line's entries, " | " between them.
menu_line() { grep -F "Context menu: " "$UI_LOG" | tail -1 | sed "s/.*Context menu: //"; }
# has ENTRY / lacks ENTRY: whether the context menu has the entry.
has() {
  [[ "| $(menu_line) |" == *"| $1 |"* ]] || ui_fail "'$1' is not in the context menu: $(menu_line)"
  echo "ok   the context menu has $1"
}
lacks() {
  [[ "| $(menu_line) |" != *"| $1 |"* ]] || ui_fail "'$1' is in the context menu: $(menu_line)"
  echo "ok   the context menu has no $1"
}

# pick_places: Offset Face started and cancelled, for the log's pick places
# of the faces: once after each fit, as the view does not move until the
# next one, and again after a command that logged places of its own.
pick_places() {
  ui_mark
  ui_step "offset face (search)"           ui_command "Offset Face"
  ui_expect_new "Pick places:" "where the faces are picked"
  ui_step "cancel it (Esc)"                ui_key Escape
}

# right_click FACE: a right click on the box's face where it is picked.
right_click() {
  local at
  at=$(ui_pick_at "face F1.b0/$1 at")
  ui_mark
  ui_step "right-click $1"                 xdotool mousemove $at click 3
  ui_expect_new "Selected: 1 face [face $1 of F1.b0" "$1 selected"
  ui_expect_new "Context menu: " "the context menu opened"
}

# side_face: SIDE, a side of the box that the view picks (side0 to side3,
# as the view is turned), from the pick places logged last.
side_face() {
  SIDE=$(tail -n +"$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)" "$UI_LOG" |
    sed -n 's/.*Pick face F1\.b0\/\(F1:side[0-3]\) at .*/\1/p' | head -1)
  [ -n "$SIDE" ] || ui_fail "no side of the box is picked in the view"
}

# open_design FILE: a design file opened in the window in place of the one
# before, which has nothing to save, and fitted.
open_design() {
  ui_mark
  ui_step "open ${1##*/} (Ctrl+O)"         ui_key ctrl+o
  ui_type_path "Open" "$1"
  ui_focus_main
  ui_expect_new "Opened $1" "${1##*/} opened" 20
  ui_step "fit (F6)"                       ui_key F6
}

# no_new "text" description: no such line since the mark.
no_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2"
  echo "ok   $2"
}

# The last full message after planning and the panel refresh is still the
# pick confirmation. A status log before the preview's hint is not enough.
expect_bed_pick_status() {
  local text=$1 description=$2 last
  ui_expect_new "Computing bed plan done in " "the bed plan completed"
  ui_expect_new "Status info: $text" "$description"
  ui_sync
  last=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    grep -E '^Computing bed plan done in |^Message band full: ' | tail -1)
  [ "$last" = "Message band full: info $text" ] ||
    ui_fail "$description: the last message after the plan was '$last'"
  echo "ok   the confirmation stays visible after the refresh"
}

# slicer_ran: waits for the fake slicer's arguments of this run.
slicer_ran() {
  for _ in $(seq 1 50); do
    [ -f "$ARGS" ] && return 0
    sleep 0.2
  done
  ui_fail "the slicer was not started"
}

# send: 3D Print through the search, then Send (Enter).
send() {
  rm -f "$ARGS"
  ui_mark
  ui_command "Send to Slicer"
  ui_expect_new "Panel Send to Slicer input format at " "the panel"
  ui_key Return
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the box shown"

echo "--- 1. Set as Print Bed Face on the top"
pick_places
right_click F1:top
has "Set as Print Bed Face"
lacks "Clear Print Bed Face"
ui_mark
ui_step "Set as Print Bed Face"            ui_menu_choose "Set as Print Bed Face"
ui_expect_new "Print bed face of Plate: F1:top" "the top is the print bed face"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file "$FILE" '.bodies[0].print_bed_face' '"F1:top"' "the file keeps it with the body"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Set Print Bed Face of Plate" "one undo step"
ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
ui_expect_new "Redo: Set Print Bed Face of Plate" "and one redo"

echo "--- 2. Another face's menu shows it"
side_face
right_click "$SIDE"
ui_expect_new "Print bed face shown: F1.b0/F1:top" "the top highlighted while the menu is open"
has "Set as Print Bed Face"
lacks "Clear Print Bed Face"
ui_step "Escape (close the menu)"          ui_key Escape
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- 3. Clear Print Bed Face, Undo"
right_click F1:top
has "Clear Print Bed Face"
lacks "Set as Print Bed Face"
ui_mark
ui_step "Clear Print Bed Face"             ui_menu_choose "Clear Print Bed Face"
ui_expect_new "Print bed face of Plate: none" "cleared"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Clear Print Bed Face of Plate" "one undo brings it back"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- 4. 3D Print turns the box over onto its top"
ui_step "3D print (Enter)"                 send
ui_expect_new "3D Print bed: Plate on F1:top, plate 128.000,128.000, transform 1.000 0.000 0.000 108.000 | 0.000 -1.000 0.000 138.000 | 0.000 0.000 -1.000 10.000" \
  "turned over, the top on the bed, centred on the plate"
slicer_ran
[ -f "$TMPDIR/mitcad-print/plate/plate.3mf" ] || ui_fail "no 3MF file"
echo "ok   the 3MF file went to the slicer"

echo "--- 5. Print Analysis starts from it"
ui_mark
ui_step "print analysis (search)"          ui_command "Print Analysis"
ui_expect_new "Print Analysis bed face: F1.b0/F1:top" "the analysis starts with the top as its bed face"
ui_step "cancel it (Esc)"                  ui_key Escape
ui_save_if_changed "$FILE"

echo "--- 6. A print bed face that is gone"
jq '.bodies[0].print_bed_face = "F9:top"' "$FILE" > "$GONE" || ui_fail "jq"
open_design "$GONE"
ui_step "3D print (Enter)"                 send
ui_expect_new "3D Print bed: Plate on F1:bottom (automatic), plate 128.000,128.000, transform 1.000 0.000 0.000 108.000 | 0.000 1.000 0.000 118.000 | 0.000 0.000 1.000 0.000; Plate: the print bed face is gone" \
  "laid on its bottom by the automatic orientation, centred, the face reported"
ui_expect_new "3D Print last line: Sent 1 body to Fake slicer. " "the last line, with more than what was sent"
last=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^3D Print last line: " | tail -1)
[[ $last =~ \ [1-9][0-9]*\ warnings?\.$ ]] || ui_fail "the last line does not count its warnings: $last"
echo "ok   the last line counts its warnings: $last"
ui_expect_new "3D Print details: Plate: the print bed face is gone" "its details name the gone face"
no_new "printed as in the design" "nothing says it is printed as in the design"
slicer_ran

echo "--- 6b. The gone face cleared from another face's menu"
pick_places
side_face
right_click "$SIDE"
has "Clear Print Bed Face"
has "Set as Print Bed Face"
ui_mark
ui_step "Clear Print Bed Face"             ui_menu_choose "Clear Print Bed Face"
ui_expect_new "Print bed face of Plate: none" "the gone face cleared"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_step "3D print (Enter)"                 send
ui_expect_new "3D Print bed: Plate on F1:bottom (automatic), plate 128.000,128.000" \
  "laid on its bottom by the automatic orientation"
slicer_ran
no_new "the print bed face is gone" "3D Print warns no more"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $GONE" "saved, so that the next design opens without a question"

echo "--- 7. A surface body that keeps a print bed face"
open_design "$SURFACE"
pick_places
right_click F1:top
has "Clear Print Bed Face"
lacks "Set as Print Bed Face"
ui_step "Escape (close the menu)"          ui_key Escape
ui_step "Escape (clear the selection)"     ui_key Escape
side_face
right_click "$SIDE"
has "Clear Print Bed Face"
lacks "Set as Print Bed Face"
no_new "Print bed face shown:" "no print bed face shown on a surface body"
ui_mark
ui_step "Clear Print Bed Face"             ui_menu_choose "Clear Print Bed Face"
ui_expect_new "Print bed face of Plate: none" "the surface body's face cleared"
# Without one, a planar face of the surface body offers none and says why
# (mitcad#1182).
ui_step "Escape (clear the selection)"     ui_key Escape
right_click F1:top
lacks "Set as Print Bed Face"
lacks "Clear Print Bed Face"
ui_expect_new "Print bed face hint: Plate is a surface body, not a closed solid: it is not printed and has no print bed face" \
  "the status line says why the surface body has no print bed face"
ui_step "Escape (close the menu)"          ui_key Escape
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $SURFACE" "saved, so that the next design opens without a question"

echo "--- 8. Send to Slicer's Bed Face (mitcad#1109)"
"$CLI" run "$WORK/model.json" --save "$FRESH" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli fresh"; }
open_design "$FRESH"
pick_places
rm -f "$ARGS"
ui_mark
ui_command "Send to Slicer"
ui_expect_new "Panel Send to Slicer input format at " "the panel"
ui_expect_new "3D Print bed face: Plate: automatic; Plate F1:bottom (automatic)" \
  "choosing the body fills Bed Face with the automatic orientation's face"
ui_step "the Bed Face row"                 ui_click_logged "Panel Send to Slicer input print_bed"
ui_expect_new "Panel Send to Slicer selecting print_bed: Selecting… (Plate: automatic)" \
  "the active row names the automatic face"
ui_expect_new "Send to Slicer marks: face F1.b0/F1:bottom" "the bottom highlighted while the panel is open"
no_new "picks not drawn beside the marks: Bodies" "the body's own highlight kept beside it"
expect_file "$FRESH" '.bodies[0].print_bed_face' 'null' "the automatic face is not stored"
ui_mark
ui_step "pick the top in Bed Face"         ui_click_pick "face F1.b0/F1:top at"
ui_expect_new "3D Print bed face set: Plate F1:top" "the top made the body's print bed face"
ui_expect_new "3D Print bed face: Plate: print bed face; Plate F1:top" "Bed Face shows it"
ui_expect_new "Panel Send to Slicer selecting print_bed: Selecting… (Plate: print bed face)" \
  "the active row names the new face"
expect_bed_pick_status "Plate: this face is now the print bed face." "the status bar confirms the pick"
ui_expect_new "Send to Slicer marks: face F1.b0/F1:top" "the highlight follows"
ui_mark
ui_step "pick the top again"               ui_click_pick "face F1.b0/F1:top at"
expect_bed_pick_status "Plate: this face is already set as the print bed face." "the repeat is acknowledged"
no_new "3D Print bed face set:" "the repeat does not change the stored face"
ui_mark
ui_step "send (Enter)"                     ui_key Return
ui_expect_new "3D Print bed: Plate on F1:top, plate 128.000,128.000, transform 1.000 0.000 0.000 108.000 | 0.000 -1.000 0.000 138.000 | 0.000 0.000 -1.000 10.000" \
  "sent turned over onto the top"
slicer_ran
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FRESH" "saved"
expect_file "$FRESH" '.bodies[0].print_bed_face' '"F1:top"' "the top stored as the body's print bed face"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Set Print Bed Face of Plate" "one undo step"
ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
ui_expect_new "Redo: Set Print Bed Face of Plate" "set again, as saved"
ui_save_if_changed "$FRESH"

echo "--- 9. Bed Face refuses a curved face"
# A sphere leaves no flat face behind the curved face for the picker to take.
cat > "$WORK/sphere.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [0, 0],
    "diameter": 40, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/sphere.json" --save "$WORK/sphere.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli sphere"; }
open_design "$WORK/sphere.mitcad"
ui_mark
ui_step "Send to Slicer"                   ui_command "Send to Slicer"
ui_expect_new "Panel Send to Slicer input print_bed at " "the Bed Face row shown"
ui_mark
ui_step "the Bed Face row"                 ui_click_logged "Panel Send to Slicer input print_bed"
ui_expect_new "Pick refused face F1.b0/" "the active row finds the sphere's face but refuses it"
ui_mark
ui_step "pick the sphere's face"           ui_click_pick "refused face F1.b0/"
ui_expect_new "not taken: Pick a flat face of a body sent." "the status bar explains the refusal"
no_new "3D Print bed face set:" "the curved face is not stored"

echo "--- 10. The bed plan in the background (mitcad#1121)"
# The panel's bed plan made 2.5 s longer; Enter typed at once, while it
# runs (not a ui_step: that waits for the job), sends once it is done.
ui_stop_app
MITCAD_TEST_JOB_SLEEP_MS="bed plan=2500" ui_start_app --open "$FRESH"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F1.b0" "the box shown"
rm -f "$ARGS"
ui_mark
ui_command "Send to Slicer"
ui_expect_new "Computing bed plan started" "the bed plan runs as a job of its own"
ui_expect_new "3D Print bed face: Planning…" "Bed Face says Planning… meanwhile"
grep -qE "Computing bed plan done in [0-9]+ ms" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the plan was done before Enter was typed"
ui_key Return
ui_expect_new "3D Print: Send waited for the bed plan (" "Enter waited for the plan, one line"
waited=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cF "3D Print: Send waited for the bed plan (")
[ "$waited" = 1 ] || ui_fail "the wait was logged $waited times"
ui_expect_new "3D Print bed face: Plate: print bed face; Plate F1:top" "the plan done: Bed Face shows the top"
ui_expect_new "3D Print bed: Plate on F1:top, plate 128.000,128.000" "then sent, on the top"
slicer_ran
# No progress dialog while the plan ran: nothing took the Enter.
tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n '1,/3D Print: Send waited for the bed plan/p' |
  grep -F "Progress dialog shown" && ui_fail "a progress dialog showed while the bed plan ran"
no_new "Progress dialog shown: bed plan" "the bed plan shows no progress dialog"
no_new "The document was read while a job computes it" "nothing read the design during the plan"
echo "ok   no progress dialog while the plan ran"

ui_finish "UI print bed"
