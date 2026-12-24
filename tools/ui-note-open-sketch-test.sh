#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/MainWindow.cpp app/MainWindowAnnotations.cpp
# check-all sources: app/MainWindowMeasurements.cpp app/MainWindowSketchCancel.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/view/MeasurementOverlay.cpp app/view/AnnotationsWindow.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/CommandSession.cpp core/model-api/src/annotations.rs
# Add Annotation… from an open sketch's context menu (mitcad#5919, the
# route mitcad#5780 added), in the Floating layout, on a new design:
#   - A sketch on XY, a line drawn and made construction geometry (X).
#   - The line right-clicked where it is selected: the context menu offers
#     Add Annotation…; its panel opens over the sketch with the line picked,
#     the note's text typed, previewed with its arrow where the line was
#     right-clicked; Add keeps the note (Note1) and the sketch stays open,
#     the note drawn on the line with it.
#   - Finish Sketch: the note stays, once.
#   - The sketch reopened (the timeline's double-click): the note drawn
#     live with it, its arrow on the line; a second line drawn, then
#     Cancel Sketch takes that back and leaves the note, made in the
#     earlier edit, as it was.
#   - Afterwards: exactly one annotation in the model and in the Annotations
#     window (Note1, a note, shown, not broken), its pick the construction
#     line, one note drawn and no preview left; reopened once more, its
#     arrow is on the line, and Finish Sketch leaves it so.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-note-open-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT

TEXT="Clearance line"
# The construction line, in sketch millimetres, and where it is
# right-clicked: a quarter of the way from its end, away from its middle
# (a point of its own) and its ends.
LINE_FROM="-30 20"
LINE_TO="30 20"
CLICK="15 20"

# no_new "text" what: the text not in the log since the mark.
no_new() {
  ui_sync
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: $(grep -F -- "$1" "$UI_LOG" | tail -1)"
  echo "ok   $2"
}

# last_is "prefix" "line" what: the last line logged with the prefix is
# the line (a state logged when it changes: its last line is the state).
last_is() {
  local last
  ui_sync
  last=$(grep -F -- "$1" "$UI_LOG" | tail -1)
  [ "$last" = "$2" ] || ui_fail "$3: '$last', not '$2'"
  echo "ok   $3"
}

# near "x y" "x y" pixels: whether two screen points are that close.
near() {
  local ax ay bx by
  read -r ax ay <<< "$1"
  read -r bx by <<< "$2"
  local dx=$((ax - bx)) dy=$((ay - by))
  [ $((dx * dx + dy * dy)) -le $(($3 * $3)) ]
}

# on_segment "x y" "x y" "x y": whether the first point lies on the
# segment between the other two, within 3 px of it and between its ends.
on_segment() {
  awk -v a="$1" -v p="$2" -v q="$3" 'BEGIN {
    split(a, A, " "); split(p, P, " "); split(q, Q, " ")
    dx = Q[1] - P[1]; dy = Q[2] - P[2]; length2 = dx * dx + dy * dy
    if (length2 < 1) exit 1
    t = ((A[1] - P[1]) * dx + (A[2] - P[2]) * dy) / length2
    if (t < 0 || t > 1) exit 1
    ex = P[1] + t * dx - A[1]; ey = P[2] + t * dy - A[2]
    exit (ex * ex + ey * ey <= 9) ? 0 : 1 }'
}

# arrow_on_line what: the note's arrow, as drawn last, on the construction
# line as the open sketch's view shows it, near where it was right-clicked
# (7 px: the view picks a curve with a tolerance). Looked at again while
# the view still moves to the sketch (its glide), as each frame logs the
# places anew.
arrow_on_line() {
  local arrow from to click
  for _ in $(seq 1 25); do
    ui_sync
    arrow=$(ui_logged_at "Annotation point Note1") || ui_failed_within "$arrow"
    from=$(ui_sketch_at $LINE_FROM) || ui_failed_within "$from"
    to=$(ui_sketch_at $LINE_TO) || ui_failed_within "$to"
    click=$(ui_sketch_at $CLICK) || ui_failed_within "$click"
    if on_segment "$arrow" "$from" "$to" && near "$arrow" "$click" 7; then
      echo "ok   $1 (the arrow at $arrow, the line from $from to $to)"
      return
    fi
  done
  ui_fail "$1: the arrow at $arrow, not on the line from $from to $to near $click"
}

# one_note what: exactly one annotation, Note1 with its text, in the model
# and drawn, no preview left.
one_note() {
  last_is "Annotations: " "Annotations: Note1 note" "$1: one annotation in the model, Note1, not broken"
  last_is "Annotations in view: " "Annotations in view: Note1" "$1: Note1 alone in the view"
  ui_sync
  grep -F "Annotations drawn: " "$UI_LOG" | tail -1 | grep -qE "^Annotations drawn: Note1 = $TEXT \([^|]*\)$" ||
    ui_fail "$1: not one note drawn: $(grep -F "Annotations drawn: " "$UI_LOG" | tail -1)"
  echo "ok   $1: one note drawn"
  # A preview logged only once one was drawn.
  local preview
  preview=$(grep -F "Annotation preview drawn: " "$UI_LOG" | tail -1)
  [ -z "$preview" ] || [ "$preview" = "Annotation preview drawn: none" ] || ui_fail "$1: a preview left: $preview"
  echo "ok   $1: no preview left"
}

# reopen: Sketch1 opened again from the timeline (the note drawn with it:
# one_note).
reopen() {
  ui_expect_log "Timeline Sketch1 at" "the timeline lists Sketch1"
  ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "Sketch1 opened again from the timeline"
}

ui_start_display
ui_start_app --chrome=floating

echo "--- A construction line in a new sketch"
ui_step "create sketch on XY"            ui_create_sketch xy
ui_expect_log "Sketch view" "the sketch's place in the view is logged"
ui_mark
ui_step "line tool (L)"                  ui_key l
ui_expect_new "Sketch tool Line" "the line tool"
ui_step "line: start"                    ui_sketch_click $LINE_FROM
ui_step "line: end"                      ui_sketch_click $LINE_TO
ui_expect_new "Added line c" "the line drawn"
# The line's curve id, as the sketch named it ("Added line c1 from …").
CURVE=$(grep -oE "^Added line c[0-9]+ " "$UI_LOG" | tail -1 | sed -E 's/^Added line (c[0-9]+) $/\1/')
[ -n "$CURVE" ] || ui_fail "no curve id logged for the line"
ui_step "end the tool (Esc Esc)"         ui_key Escape Escape
ui_mark
ui_step "select the line"                ui_sketch_click $CLICK
ui_expect_new "Selected: 1 sketch curve" "the line selected"
ui_step "construction (X)"               ui_key x
ui_expect_new "Construction on:" "the line is construction geometry"
grep -F "Construction on:" "$UI_LOG" | tail -1 | grep -qE "\b$CURVE\b" || ui_fail "$CURVE not made construction geometry"

echo "--- Add Annotation… from the open sketch's context menu"
ui_mark
ui_step "right-click the line"           ui_sketch_click $CLICK 3
ui_expect_new "Context menu: " "the sketch's context menu"
grep -F "Context menu: " "$UI_LOG" | tail -1 | sed "s/…/.../g" | grep -qE "(: | \| )Add Annotation\.\.\.( \||$)" ||
  ui_fail "Add Annotation… is not in the menu: $(grep -F "Context menu: " "$UI_LOG" | tail -1)"
echo "ok   Add Annotation… offered on the one curve selected"
ui_mark
ui_step "Add Annotation…"                ui_menu_choose "Add Annotation…"
ui_expect_new "Add Annotation in sketch F1 on sketch curve $CURVE of F1" "started on the construction line"
ui_expect_new "Command Add Annotation… started" "its panel opened"
no_new "Sketch finished" "the sketch stays open"
ui_mark
ui_type_in "Panel Add Annotation… input text" "$TEXT"
ui_expect_new "Annotation preview drawn: Note1 = $TEXT" "the note previewed"
ui_expect_new "Annotation preview point Note1 at" "its arrow placed"
no_new "Preview Add Annotation…: failed" "no failure: the line is a note's pick"
preview=$(ui_logged_at "Annotation preview point Note1") || ui_failed_within "$preview"
clicked=$(ui_sketch_at $CLICK) || ui_failed_within "$clicked"
near "$preview" "$clicked" 7 || ui_fail "the preview's arrow at $preview, not where the line was right-clicked ($clicked)"
echo "ok   the preview's arrow where the line was right-clicked"
ui_mark
ui_step "add (Ctrl+Enter)"               ui_key ctrl+Return
ui_expect_new "Annotation kept: Note1" "the note added"
ui_expect_new "Done Add Annotation…" "the panel closed"
no_new "Sketch finished" "the sketch still open after Add"
arrow_on_line "the note drawn on the line in the open sketch"
one_note "after Add"

echo "--- Finish Sketch"
ui_mark
ui_step "Finish Sketch"                  ui_click_logged "Ribbon button sketch.finish"
ui_expect_new "Sketch finished" "the sketch finished"
one_note "after Finish Sketch"

echo "--- Reopened, a line more, Cancel Sketch"
ui_mark
reopen
arrow_on_line "the note on the line in the reopened sketch"
ui_mark
ui_step "line tool (L)"                  ui_key l
ui_expect_new "Sketch tool Line" "the line tool"
ui_step "line: start"                    ui_sketch_click -30 -20
ui_step "line: end"                      ui_sketch_click 30 -20
ui_expect_new "Added line c" "a second line drawn"
ui_step "end the tool (Esc Esc)"         ui_key Escape Escape
ui_mark
ui_step "Cancel Sketch"                  ui_click_logged "Ribbon button sketch.cancel"
ui_expect_new "Sketch cancelled: Sketch1, " "the sketch cancelled"
ui_sync
grep -F "Sketch cancelled: Sketch1, " "$UI_LOG" | tail -1 | grep -qE "Sketch1, [1-9][0-9]* step\(s\) taken back$" ||
  ui_fail "the second line not taken back: $(grep -F "Sketch cancelled: " "$UI_LOG" | tail -1)"
echo "ok   the reopened edit's line taken back"
one_note "after Cancel Sketch"

echo "--- The Annotations window: one note, on the line"
ui_mark
ui_step "Annotations (search)"           ui_command "Annotations"
ui_expect_new "Annotations window opened: 1 annotation(s)" "the window lists one annotation"
ui_expect_new "Annotations shown rows: Note1" "its one row is Note1"
ui_sync
grep -F "Annotations row Note1: " "$UI_LOG" | tail -1 | grep -qE "^Annotations row Note1: [^,]*, .*, shown$" ||
  ui_fail "Note1's row not shown or broken: $(grep -F "Annotations row Note1: " "$UI_LOG" | tail -1)"
echo "ok   Note1 shown, not broken"
ui_expect_new "Annotations row Note1 at" "its row laid out"
ui_step "select Note1"                   ui_click_logged "Annotations row Note1"
ui_expect_new "Annotations selected: Note1" "its row selected"
ui_expect_new "Annotation picks highlighted: Note1: sketch curve $CURVE of F1" "its pick is the construction line"
ui_focus_dialog '^Annotations$'
ui_step "close the window (Escape)"      ui_key Escape
ui_focus_main

echo "--- Reopened once more: the arrow on the line"
ui_mark
reopen
arrow_on_line "the note on the line after Cancel Sketch"
one_note "reopened after Cancel Sketch"
ui_mark
ui_step "Finish Sketch"                  ui_click_logged "Ribbon button sketch.finish"
ui_expect_new "Sketch finished" "the sketch finished"
one_note "at the end"

ui_finish "Add Annotation… from an open sketch's context menu, kept through Finish, reopen and Cancel Sketch"
