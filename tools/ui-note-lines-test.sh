#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMake.cpp app/framework/CommandPanel.cpp app/framework/TypedTextLog.cpp
# check-all sources: app/sketch/TextCommands.cpp app/view/MeasurementOverlay.cpp app/view/MeasurementDrawing.cpp
# check-all sources: app/view/AnnotationsWindow.cpp app/view/AnnotationDialogs.cpp core/model-api/src/annotations.rs
# A note of several lines typed while it is added (mitcad#6044, GitHub
# mitcad/Mitcad#1868), on a design mitcad-cli makes: a cylinder 20 mm
# across and 10 high (Cylinder1, F1.b0, its top edge E{F1:side0|F1:top}).
#   - Add Annotation… on the top edge; its Text box clicked, "Deburr"
#     typed, Enter, "all edges" typed: the box has the two lines, Enter
#     added nothing, and the preview shows both ("Deburr / all edges", the
#     label's lines in words).
#   - Ctrl+Enter adds the note (Note1); its 3D label has the two lines.
#   - The Annotations window: Note1, a note, "Deburr / all edges", shown.
#   - Edit Annotation opens with its lines: OK with nothing changed asks
#     for no change (its Text box has the note's text, lines and all).
#   - Saved: the note's text is "Deburr\nall edges".
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-note-lines-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-note-lines.XXXXXX")
FILE=$WORK/note.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

EDGE="edge F1.b0/E{F1:side0|F1:top}"

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
    "diameter": 20, "height": 10, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# no_new "text" what: the text not in the log since the mark.
no_new() {
  ui_sync
  grep -qF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$2: $(grep -F -- "$1" "$UI_LOG" | tail -1)"
  echo "ok   $2"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "the design opened"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown"

echo "--- Add Annotation… on the top edge, two lines typed"
ui_mark
ui_step "Add Annotation…"                  ui_click_logged "Ribbon button make.note"
ui_expect_new "Command Add Annotation… started" "Add Annotation… started"
ui_expect_new "Pick $EDGE at" "the top edge's pick place"
ui_expect_new "Panel Add Annotation… input text at" "its Text box placed"
ui_mark
ui_step "pick the top edge"                ui_click_pick "$EDGE at"
ui_expect_new "Add Annotation… Pick: 1 edge" "the top edge picked"
ui_mark
ui_step "click the Text box"               ui_click_logged "Panel Add Annotation… input text"
ui_sync
ui_step "type the first line"              xdotool type --delay 40 -- "Deburr"
ui_expect_new "Panel field text: Deburr" "the first line typed"
ui_expect_new "Annotation preview drawn: Note1 = Deburr" "the note previewed"
ui_mark
ui_step "a new line (Enter)"               ui_key Return
ui_step "type the second line"             xdotool type --delay 40 -- "all edges"
ui_expect_new "Panel field text: Deburr\\nall edges" "the box has the two lines"
ui_expect_new "Annotation preview drawn: Note1 = Deburr / all edges" "the preview shows both lines"
no_new "Annotation kept: " "Enter added no note"
no_new "Done Add Annotation…" "Enter left the panel open"

echo "--- Ctrl+Enter adds the note"
ui_mark
ui_step "add (Ctrl+Enter)"                 ui_key ctrl+Return
ui_expect_new "Panel Add Annotation…: Ctrl+Enter in a text box is OK" "Ctrl+Enter is Add"
ui_expect_new "Annotation kept: Note1" "the note added"
ui_expect_new "Done Add Annotation…" "the panel closed"
ui_expect_new "Annotations drawn: Note1 = Deburr / all edges (" "its 3D label has the two lines"
ui_expect_new "Annotation label Note1 at" "its label placed"

echo "--- The Annotations window and Edit Annotation"
ui_mark
ui_step "Annotations (search)"             ui_command "Annotations"
ui_expect_new "Annotations window opened: 1 annotation(s)" "the window lists one annotation"
ui_expect_new "Annotations row Note1 at" "its row laid out"
ui_sync
grep -F "Annotations row Note1: " "$UI_LOG" | tail -1 | grep -qE "^Annotations row Note1: note, Deburr / all edges, .*, shown$" ||
  ui_fail "Note1's row: $(grep -F "Annotations row Note1: " "$UI_LOG" | tail -1)"
echo "ok   Note1's row: a note, its two lines, shown"
ui_double_click_expect "Annotations row Note1" "Edit Annotation dialog opened: Note1 note" "its editor opened"
ui_mark
ui_focus_dialog '^Edit Annotation$'
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Edit Annotation dialog: {}" "Edit Annotation opened with the note's lines: nothing changed"
ui_focus_dialog '^Annotations$'
ui_step "close the window (Escape)"        ui_key Escape
ui_focus_main

echo "--- Saved"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
grep -qF '"Deburr\nall edges"' "$FILE" || ui_fail "the saved note's text is not \"Deburr\\nall edges\""
echo "ok   the saved note's text has its line break"

ui_finish "a note of two lines typed in Add Annotation…"
