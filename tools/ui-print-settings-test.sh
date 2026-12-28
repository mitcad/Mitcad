#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/framework/NoteRow.cpp app/framework/CommandPanel.cpp app/browser app/view app/files
# check-all sources: app/framework/DocumentSession.cpp app/OcctViewer.cpp app/MainWindowContextMenu.cpp core/model core/model-commands core/model-leaves core/model-cam core/3mf core/vcs tools/cli
# Print settings and materials (mitcad#640, mitcad#654, mitcad#655) through
# the real UI, on a design of two boxes:
#   1. 3D Print with 3MF: with no process chosen (Slicer default) Own
#      settings names Body2's own walls (mitcad#747); Import from Slicer…
#      of a slicer's project (a 3MF
#      in OrcaSlicer's form, written by mitcad-cli): the Printer and Process
#      rows show the imported ones, the line at the panel's end says where
#      the materials went, Details… shows the whole report; Cancel keeps
#      the import, one undo step.
#   2. Edit processes…, the Process picker's last row (no pencil beside
#      the row, mitcad#1134): the Processes manager (mitcad#1135) on the
#      design's process; the search finds Sparse infill density by its
#      plain name, 250 % is refused at the field, 25 typed and Enter is one
#      undo step; Copy to puts it into My library, where it is a row of its
#      own, the design's row naming it. It is clicked while 3D Print's bed
#      plan still runs (held by MITCAD_TEST_JOB_HOLD, mitcad#7183): the plan
#      gives way, reads nothing during the save and is planned again after
#      it. New asks where (This design first)
#      and makes one in this design as its process at once; Delete asks
#      first, naming what uses it and the outcome; Use in this design takes
#      My library's Standard. Another design changes Standard in My
#      library: the Processes manager asks once, and Keep this design's
#      settings keeps the design's values.
#      Its Import from Slicer… (mitcad#829) brings a Bambu Studio project's
#      printer and process into the design, selected, with Details… and
#      nothing left unread (its two filaments are slowed for cooling on
#      overhangs from 95%, mitcad#654); one undo takes the import back.
#      3D Print's New process… twice makes Process 1 and Process 2,
#      listed above a separator and the action, Edit processes… after it;
#      Up from the action skips the separator (mitcad#828); undone again.
#   3. Show Build Volume, and 3D Print to a (fake) QIDI Studio sends a 3MF
#      with QIDI Studio's print settings.
#   4. 3D Print chosen and sent by Enter at once, with the exports made
#      slow (mitcad#888): the panel's question about changed library
#      profiles, due a moment after it opens, waits for the export's job
#      instead of reading the document during it.
#   5. Copy to in the Processes manager while the panel's bed plan runs,
#      both made slow (mitcad#7052): the plan gives way, and its answer is
#      shown after the copy's job, not in that job's wait.
# Materials and Property Sets with these settings:
# tools/ui-print-settings-properties-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-settings-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-print-settings.XXXXXX)
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/boxes.mitcad
# The user's library of materials and profiles in the test's own folder.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
# The app's temporary folder, where 3D Print's files go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR"
ARGS=$WORK/slicer-args.txt

# expect_file filter expected description: a jq filter on the saved file.
expect_file() {
  local actual
  actual=$(jq -c "$1" "$FILE") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# Ctrl+S is the main window's shortcut: not one of a print window's.
save() {
  ui_focus_main
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

# The slicer's project: a box of PLA with a 256 mm bed printer and a
# standard process, exported for OrcaSlicer.
cat > "$WORK/slicer.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "create_print_profile", "kind": "printer", "name": "Bench X 0.4 nozzle",
   "values": {"bed_shape": [[0, 0], [256, 0], [256, 256], [0, 256]], "max_print_height": 250,
              "nozzle_diameter": 0.4, "printer_settings_id": {"orcaslicer": "Bench X 0.4 nozzle"}}},
  {"cmd": "create_print_profile", "kind": "process", "name": "Standard",
   "values": {"layer_height": 0.2, "perimeters": 3, "fill_density": 15}},
  {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
   "value": "bench-x-0-4-nozzle"},
  {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile", "value": "standard"},
  {"cmd": "set_component_material", "component": "C0", "material": "pla"},
  {"cmd": "export", "path": "$WORK/plate.3mf", "dialect": "orcaslicer"}
]
EOF
"$CLI" run "$WORK/slicer.json" --save "$WORK/slicer.mitcad" > "$WORK/cli-slicer.log" 2>&1 ||
  { cat "$WORK/cli-slicer.log"; ui_fail "mitcad-cli (the slicer's project)"; }
[ -s "$WORK/plate.3mf" ] || ui_fail "the slicer's project was not written"

# A Bambu Studio project (mitcad#654): two boxes of two materials whose
# filaments are slowed for cooling on overhangs from 95%.
cat > "$WORK/mount.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, 0],
    "length": 20, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "create_print_profile", "kind": "printer", "name": "Bench Mini 0.4 nozzle",
   "values": {"bed_shape": [[0, 0], [180, 0], [180, 180], [0, 180]], "max_print_height": 180,
              "nozzle_diameter": 0.4, "printer_settings_id": {"bambu_studio": "Bench Mini 0.4 nozzle"}}},
  {"cmd": "create_print_profile", "kind": "process", "name": "Extra Fine", "values": {"layer_height": 0.08}},
  {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
   "value": "bench-mini-0-4-nozzle"},
  {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile", "value": "extra-fine"},
  {"cmd": "create_material", "id": "mount-pla", "name": "Mount PLA", "based_on": "pla",
   "filament": {"overhang_threshold_participating_cooling": "95"}},
  {"cmd": "create_material", "id": "mount-abs", "name": "Mount ABS", "based_on": "abs",
   "filament": {"overhang_threshold_participating_cooling": "95"}},
  {"cmd": "set_component_material", "component": "C0", "material": "mount-pla"},
  {"cmd": "set_body_material", "uid": "F2.b0", "material": "mount-abs"},
  {"cmd": "export", "path": "$WORK/mount.3mf", "dialect": "bambu_studio"}
]
EOF
"$CLI" run "$WORK/mount.json" --save "$WORK/mount.mitcad" > "$WORK/cli-mount.log" 2>&1 ||
  { cat "$WORK/cli-mount.log"; ui_fail "mitcad-cli (the Bambu Studio project)"; }
[ -s "$WORK/mount.3mf" ] || ui_fail "the Bambu Studio project was not written"

# The design: a 20 mm box at the origin and one 300 mm away, the far one
# (Body2) with walls of its own and no printer or process yet (mitcad#747);
# Body1 of ABS, the one filament that section 3 sends.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [300, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "set_property", "owner": "F2.b0", "set": "Print Process", "key": "perimeters", "value": 4},
  {"cmd": "set_body_material", "uid": "F1.b0", "material": "abs"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# A fake QIDI Studio: writes the arguments it was started with; the 3MF
# format remembered.
cat > "$WORK/fake-slicer.sh" << EOF
#!/bin/sh
printf '%s\n' "\$@" > "$ARGS.part"
mv "$ARGS.part" "$ARGS"
EOF
chmod +x "$WORK/fake-slicer.sh"
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[print]\nslicerName=QIDI Studio (fake)\nslicerProgram=%s\nformat=3mf\n' "$WORK/fake-slicer.sh" \
  > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

ui_start_display
# The bed plan is held while this file exists (Copy to below, mitcad#7183);
# a save into a library lasts long enough for the window's events, the end
# of the plan given up among them, to run meanwhile.
HOLD=$WORK/hold-bed-plan
MITCAD_TEST_JOB_HOLD="bed plan=$HOLD" MITCAD_TEST_JOB_SLEEP_MS=save_to_print_library=300 \
  ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F2.b0 at" "the boxes are in the view"

echo "--- 1. 3D Print: Import from Slicer…, its line and Details…"
ui_mark
ui_command "Send to Slicer"
ui_expect_new "3D Print printer: Slicer default" "the design has no printer yet"
ui_expect_new "Panel Send to Slicer note process_overrides: Body2: Walls [Edit]" \
  "Own settings names Body2's own walls with the process at Slicer default (mitcad#747)"
ui_expect_new "Panel Send to Slicer action import.0 at" "Import from Slicer… is shown with 3MF"
ui_step "Import from Slicer…"              ui_click_logged "Panel Send to Slicer action import.0"
ui_type_path "Import from Slicer" "$WORK/plate.3mf"
ui_focus_main
ui_expect_new "Imported print settings from plate.3mf: printers: Bench X 0.4 nozzle; processes: Standard" \
  "the printer and the process came in"
ui_expect_new "3D Print import: plate.3mf imported" \
  "the line names the file, nothing failed"
ui_expect_new "[Import from Slicer…] [plate.3mf imported]" \
  "one button, the line under it the link to Details"
ui_expect_new "[Assign…]" "the Materials row offers the new material to the bodies"
ui_expect_new "3D Print printer: design/bench-x-0-4-nozzle" "the Printer row shows the imported printer"
ui_expect_new "3D Print process: design/standard" "and the Process row the process"
ui_expect_new "Panel Send to Slicer action import.1 at" "Details… has its place"
ui_mark
ui_step "Details…"                         ui_click_logged "Panel Send to Slicer action import.1"
ui_expect_new "Import details opened: " "the whole report opened"
# The export names the family's application (BambuStudio-…) for every
# member, so the import reads the file as Bambu Studio's project; a project
# OrcaSlicer itself wrote names OrcaSlicer (core print_files tests).
ui_expect_new "Import details: Imported plate.3mf (Bambu Studio) into this design." "its first line"
ui_expect_new "Import details: Printer: Bench X 0.4 nozzle" "the printer by name"
ui_focus_dialog '^Import Details$'
ui_step "close the report (Esc)"           ui_key Escape
ui_expect_new "Import details closed" "the report closed"
ui_focus_main
ui_mark
ui_step "Cancel the panel (Esc)"           ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "the panel closed"
save
expect_file '[.print_profiles[] | .id]' '["bench-x-0-4-nozzle","standard"]' "Cancel kept the import"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Import Print Settings plate.3mf" "one undo step"
ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
ui_expect_new "Redo: Import Print Settings plate.3mf" "redone"

echo "--- 2. The Processes manager: Edit processes…, the Process picker's last row (mitcad#1134, mitcad#1135)"
# open_process_picker: a click on Process opens its picker (mitcad#1108),
# a window of its own that takes the keyboard.
open_process_picker() {
  ui_click_logged "Panel Send to Slicer input process"
  for _ in $(seq 1 40); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Process picker opened: " && break
    sleep 0.2
  done
  ui_focus_dialog '^Process Picker$'
}
ui_mark
ui_command "Send to Slicer"
ui_expect_new "Panel Send to Slicer input process at" "the Process row"
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Panel Send to Slicer button_process at"; then
  ui_fail "a button beside the Process row"
fi
echo "ok   no button beside the Process row"
ui_step "Process"                          open_process_picker
xdotool type --delay 40 -- "Edit processes"
ui_expect_new "Process picker search: Edit processes, first Edit processes…" "the search finds the row"
ui_step "Edit processes…"                  ui_key Return
ui_expect_new "Process picker chose: Edit processes…" "the picker's row chosen"
ui_expect_new "3D Print process edit: design/standard" "on the design's process"
ui_expect_new "Processes opened" "the Processes manager opened"
ui_expect_new "Profile selected: process Standard (design)" "on the design's process"
ui_expect_new "Processes editing: Editing: this design only" "the editor says where it is edited"
ui_expect_new "Profile Standard value fill_density = 15 %" "the infill density in its own unit"
ui_expect_new "Processes duplicate at" "its buttons are under the list"
ui_expect_new "Processes settings search at" "its search has its place"
ui_focus_dialog '^Processes$'
ui_mark
ui_step "search 'infill density'"          ui_click_logged "Processes settings search"
xdotool type --delay 40 "infill density"
ui_sync
ui_expect_new "Processes settings field fill_density at" "the search finds the field"
ui_step "the field"                        ui_click_logged "Processes settings field fill_density"
ui_key ctrl+a
xdotool type --delay 40 "250"
ui_key Return
ui_expect_new "Setting fill_density refused: " "250 % is refused at the field"
summary=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Profile Standard (design) fill_density = 250" | tail -1)
[ -z "$summary" ] || ui_fail "250 % was taken: $summary"
echo "ok   and not saved"
# The value saved has the print bed planned again: held, that plan still
# runs when Copy to is clicked (mitcad#7183).
: > "$HOLD"
ui_mark
ui_key ctrl+a
xdotool type --delay 40 "25"
ui_key Return
ui_expect_new "Profile Standard (design) fill_density = 25 %" "Enter saved it"
ui_expect_new "Profile Standard value fill_density = 25 %" "the window shows the model's value"
# bed_plan_held: a bed plan started since the mark and still runs, seen
# twice in a row (a read beside the panel makes it give way and start again).
bed_plan_held() {
  local seen=0 last
  for _ in $(seq 1 60); do
    last=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^Computing bed plan(:| )' | tail -1) || last=""
    if [ "$last" = "Computing bed plan started" ]; then
      seen=$((seen + 1))
      [ "$seen" -lt 2 ] || return 0
    else
      seen=0
    fi
    sleep 0.2
  done
  ui_fail "the bed plan does not run: '$last'"
}
bed_plan_held
echo "ok   the bed plan still runs"
# Copy to (mitcad#1135): no project, so My library at once; the design's
# row stays selected and names its source. Not a ui_step: that waits for
# the plan's end first.
ui_mark
ui_click_logged "Processes copy_to"
ui_expect_new "Profile copied to user: Standard" "copied to My library while the bed plan ran"
mv "$HOLD" "$HOLD.released"
ui_expect_new "Computing bed plan done in " "the bed planned again after the save"
# The save goes from start to end with nothing of the plan in it (before, the
# end of the plan given up came in the save's wait and filled the panel's rows
# from the model there, which ended MitCad). That end waits for the idle point
# after the save (mitcad#7052); the panel has shown the design the save
# changed by then and asked for the plan that starts here, so the old plan's
# end is dropped and logs no "cancelled, planned again".
steps=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
  sed -n -E 's/^Computing bed plan: gives way after .*/gives way/p
             s/^Computing bed plan (started|cancelled|done).*/plan \1/p
             s/^Computing save_to_print_library (started|done).*/save \1/p
             s/^3D Print bed plan: cancelled, planned again$/planned again/p' | paste -sd '|')
case "$steps" in
  "gives way|plan cancelled|save started|save done|plan started|"*"plan done"*)
    echo "ok   the plan gave way to the save, cancelled, and was planned again after it" ;;
  *) ui_fail "the bed plan and Copy to ran as '$steps'" ;;
esac
if grep -qF "The document was read while a job computes it" "$UI_LOG"; then
  ui_fail "the document was read while the copy was saved"
fi
echo "ok   nothing read the design during the save"
ui_expect_new "Processes row: process/standard Standard (user)" "a row of its own in My library"
ui_expect_new "Processes editing: Editing: this design only — My library's Standard stays as it is" \
  "the design's row says its source stays as it is"

echo "--- 2b. The Processes manager: New asks where, the design's at once; Delete asked"
ui_mark
ui_step "New"                              ui_click_logged "Processes new"
ui_expect_new "Processes new menu: This design | My library" "New asks where, This design first"
ui_key Down Return
ui_expect_new "Profile created: process " "a new process in this design"
ui_expect_new "Profile shown: process " "the window shows it"
created=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Profile shown: process " | tail -1 | sed 's/.*Profile shown: process \(.*\) (design).*/\1/')
[ -n "$created" ] || ui_fail "no name of the new process"
ui_expect_new "$created (design), the design's" "made the design's process in the same step"
ui_expect_new "Processes copy_to at" "Copy to for the user's own new process"
ui_expect_new "Processes delete at" "Delete has its place"
ui_mark
ui_step "Delete"                           ui_click_logged "Processes delete"
ui_expect_new "Processes delete: Delete $created from this design? This design then uses Slicer default." \
  "Delete asks first and says what follows"
ui_focus_dialog '^Delete$'
ui_step "Delete (Alt+D)"                   ui_key alt+d
ui_expect_new "Profile deleted: $created (design)" "deleted"
ui_focus_dialog '^Processes$'
ui_expect_new "Processes user item Standard at" "My library's Standard is listed"
ui_step "My library's Standard"            ui_click_logged "Processes user item Standard"
ui_expect_new "Profile selected: process Standard (user)" "Standard selected"
ui_expect_new "Processes editing: Editing: My library — every design of yours can use it" \
  "edited in My library"
ui_mark
ui_step "Use in this design"               ui_click_logged "Processes use"
ui_expect_new "Profile used in this design: process Standard" "the design's process again"
ui_step "close"                            ui_click_logged "Processes close"
ui_focus_main
ui_mark
ui_step "close the panel (Esc)"            ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "the panel closed"
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: " "the choice is one undo step"
ui_step "redo (Ctrl+Y)"                    ui_key ctrl+y
ui_expect_new "Redo: " "redone"

echo "--- 2c. Changed in another design: asked once, Keep This Design's Settings"
# Another design changes Standard in My library: its next version, another
# layer height.
cat > "$WORK/other.json" << 'EOF'
[
  {"cmd": "edit_print_profile", "library": "user", "id": "standard", "values": {"layer_height": 0.28}}
]
EOF
"$CLI" run "$WORK/other.json" --save "$WORK/other.mitcad" > "$WORK/cli-other.log" 2>&1 ||
  { cat "$WORK/cli-other.log"; ui_fail "mitcad-cli (another design's change)"; }
ui_mark
ui_command "Processes"
ui_expect_new "Profile selected: process Standard (design)" "on the design's process, its copy"
ui_expect_new "Processes changed elsewhere: Standard" "asked about the other design's change"
ui_focus_dialog '^Changed in Another Design$'
ui_step "Keep (Esc)"                        ui_key Escape
ui_expect_new "Processes changed elsewhere: keep" "the design keeps its values"
ui_expect_new "Profile Standard: decline_print_library_update" "kept, one undo step"
ui_expect_new "Profile Standard value layer_height = 0.2 mm" "the design's layer height stays"
ui_focus_dialog '^Processes$'

echo "--- 2d. The Processes manager: Import from Slicer… into the design, one undo step (mitcad#829)"
ui_expect_log "Processes import at" "Import from Slicer… has its place"
ui_mark
ui_expect_log "Processes import_into at" "the box that says where the import goes, This design by default"
ui_step "Import from Slicer…"              ui_click_logged "Processes import"
ui_type_path "Import from Slicer" "$WORK/mount.3mf"
ui_expect_new "Imported print settings from mount.3mf: printers: Bench Mini 0.4 nozzle; processes: Extra Fine" \
  "the project's printer and process came into the design"
ui_expect_new "Processes import: mount.3mf imported" "the line names the file"
summary=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Processes import: mount.3mf imported" | tail -1)
case $summary in
  *"not read"*) ui_fail "95% was not read: $summary" ;;
esac
echo "ok   every setting was read, 95% too"
ui_expect_new "Profile selected: process Extra Fine (design)" "the process read is selected"
ui_expect_new "Extra Fine (design), the design's" "the design's process now"
ui_expect_new "Processes details at" "Details… beside the line"
ui_focus_dialog '^Processes$'
ui_mark
ui_step "Details…"                         ui_click_logged "Processes details"
ui_expect_new "Import details: Imported mount.3mf (Bambu Studio) into this design." "the import's report"
ui_expect_new "Import details: Process: Extra Fine" "the process by name"
ui_focus_dialog '^Import Details$'
ui_step "close the report (Esc)"           ui_key Escape
ui_expect_new "Import details closed" "the report closed"
ui_focus_dialog '^Processes$'
ui_step "close"                            ui_click_logged "Processes close"
# The printer read is the design's too: the Printers manager lists it
# (mitcad#1135: the Processes manager lists processes only).
ui_focus_main
ui_mark
ui_command "Printers"
ui_expect_new "Printers opened" "the Printers manager opened"
ui_expect_new "Bench Mini 0.4 nozzle (design), the design's" "the design's printer now"
ui_focus_dialog '^Printers$'
ui_step "close (Esc)"                      ui_key Escape
ui_focus_main
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "Undo: Import Print Settings mount.3mf" "one undo step takes the import back"

echo "--- 2e. 3D Print: New process… twice makes Process 1 and Process 2, the action below a separator (mitcad#828)"
# new_process n: New process…, the box's entry before the last (Down past
# every profile and the separator to Edit processes…, then one up), makes
# Process n, the design's at once, and opens it in the Processes manager,
# which is closed again.
new_process() {
  ui_mark
  ui_step "Process"                        open_process_picker
  xdotool key --delay 80 --repeat 30 Down
  xdotool key --delay 80 Up
  ui_step "New process…"                   ui_key Return
  ui_expect_new "3D Print process new: Process $1 (" "New process… made Process $1"
  ui_expect_new "Processes opened" "and opened it"
  ui_focus_dialog '^Processes$'
  ui_step "close"                          ui_click_logged "Processes close"
  ui_focus_main
}
ui_mark
ui_command "Send to Slicer"
ui_expect_new "Panel Send to Slicer input process at" "the Process row"
new_process 1
new_process 2
# The box: the profiles by name, then a separator line, then the actions,
# Edit processes… last (mitcad#1134, mitcad#1135).
listed=""
for _ in $(seq 1 30); do
  listed=$(grep -F "Panel Send to Slicer options process: " "$UI_LOG" | tail -1)
  case "$listed" in *"| Process 1 | Process 2 "*"| --- | New process… | Edit processes…") break ;; esac
  sleep 0.2
done
case "$listed" in
  *"| Process 1 | Process 2 "*"| --- | New process… | Edit processes…")
    echo "ok   Process 1 and Process 2 listed above the separator, New process… and Edit processes…" ;;
  *) ui_fail "the Process box lists '${listed#*: }'" ;;
esac
case "$listed" in *"New Process"*) ui_fail "a new profile named New Process: '${listed#*: }'" ;; esac
# The keyboard skips the separator: one up from New process… (two from
# Edit processes…, the last) is the last profile, chosen at
# once (no window opens, no separator chosen).
ui_mark
open_process_picker
xdotool key --delay 80 --repeat 30 Down
xdotool key --delay 80 --repeat 2 Up
ui_key Return
ui_focus_main
ui_expect_new "3D Print process: " "one up from New process… is chosen at once"
ui_sync
chosen=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "3D Print process: " | tail -1)
chosen=${chosen#*3D Print process: }
case "$chosen" in
  __*|*" "*|"") ui_fail "Up from New process… chose '$chosen', not a profile" ;;
  */*) ;;
  *) ui_fail "Up from New process… chose '$chosen', not a profile" ;;
esac
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Processes opened"; then
  ui_fail "Up from New process… ran New process… again"
fi
echo "ok   the separator is skipped: $chosen chosen"
ui_mark
ui_step "close the panel (Esc)"            ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "the panel closed"
# Back to the design as it was: the choice and the two new processes.
ui_step "undo the choice"                  ui_key ctrl+z
ui_step "undo Process 2"                   ui_key ctrl+z
ui_expect_new "Undo: Create Profile Process 2" "Process 2 was one undo step"
ui_step "undo Process 1"                   ui_key ctrl+z
ui_expect_new "Undo: Create Profile Process 1" "Process 1 too"

echo "--- 3. Show Build Volume, and 3D Print to QIDI Studio"
ui_mark
ui_step "Show Build Volume (search)"       ui_command "Show Build Volume"
ui_expect_new "Show build volume on" "on"
ui_expect_new "Build volume: Bench X 0.4 nozzle 256 x 256 x 250 mm, outside: Body2" \
  "the printer's bed and height; the far box does not fit"
rm -f "$ARGS"
ui_mark
ui_command "Send to Slicer"
ui_expect_new "3D Print printer: Bench X 0.4 nozzle" "the panel shows the design's printer"
ui_key Return
ui_expect_new "3D Print: print settings for qidi_studio, filaments 1" "QIDI Studio's settings, one filament"
for _ in $(seq 1 50); do
  [ -f "$ARGS" ] && break
  sleep 0.2
done
[ -f "$ARGS" ] || ui_fail "the slicer was not started"
grep -q '\.3mf$' "$ARGS" || ui_fail "the slicer got no 3MF: $(cat "$ARGS")"
echo "ok   the slicer got the 3MF"

echo "--- 4. Send at once, while the panel's question waits (mitcad#888)"
# The exports made slow; 3D Print chosen in the search and sent by Enter
# in one go, before the panel's deferred question about changed library
# profiles ran: the export's job runs it, and it waits for the job's end
# instead of reading the document. Up to three tries, for keys that come
# apart.
ui_stop_app
MITCAD_TEST_JOB_SLEEP_MS=export=1500 ui_start_app --open "$FILE" --no-native-dialogs
deferred=0
for attempt in 1 2 3; do
  ui_focus_main
  ui_mark
  ui_step "Send to Slicer search"          ui_key s
  xdotool type --delay 40 "Send to Slicer"
  ui_sync
  xdotool key --delay 1 Return Return
  # Keys that come apart (mitcad#2189): under load the app read both
  # Returns while the search still had the keyboard (its choice starts the
  # command a moment later), so the search chose twice and the panel got
  # none. That try's panel is cancelled and the next try types again.
  ui_expect_new "3D Print printer: " "try $attempt: the panel opened"
  ui_sync
  if [ "$(grep -c '^Command search chose ' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"))" -gt 1 ] &&
    [ "$(grep -c '^3D Print last line: ' < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"))" = 0 ]; then
    echo "note: try $attempt: both Returns went to the search, none to the panel"
    ui_step "cancel the panel (Esc)"       ui_key Escape
    continue
  fi
  ui_expect_new "3D Print last line: " "try $attempt: sent" 60
  grep -q "The document was read while a job computes it" "$UI_LOG" && ui_fail "the document was read during the export"
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "3D Print: library changes asked after the job"; then
    deferred=1
    break
  fi
  echo "note: try $attempt: the question ran before the export"
done
[ "$deferred" = 1 ] || ui_fail "the export never met the panel's question in three tries"
echo "ok   the question waited for the export's end"

echo "--- 5. Copy to while the bed plan runs: the plan's answer after the copy (mitcad#7052)"
# The plan has done its work and only sleeps when Copy to stops it, so it
# ends as done, not cancelled, and its completion shows the panel again,
# which reads the document. The copy's job is long enough for its wait to
# run the event loop, and short enough for no progress dialog. The slicer's
# project has a process Standard of its own; My library is empty.
ui_stop_app
cp "$WORK/slicer.mitcad" "$WORK/gives-way.mitcad"
MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library-gives-way \
  MITCAD_TEST_JOB_SLEEP_MS="bed plan=4000,save_to_print_library=300" \
  ui_start_app --open "$WORK/gives-way.mitcad" --no-native-dialogs
ui_mark
ui_command "Send to Slicer"
ui_expect_new "Panel Send to Slicer input process at" "the Process row"
ui_step "Process"                          open_process_picker
xdotool type --delay 40 -- "Edit processes"
ui_expect_new "Process picker search: Edit processes, first Edit processes…" "the search finds the row"
ui_step "Edit processes…"                  ui_key Return
ui_expect_new "Profile selected: process Standard (design)" "on the design's process"
ui_focus_dialog '^Processes$'
ui_mark
ui_step "search 'infill density'"          ui_click_logged "Processes settings search"
xdotool type --delay 40 "infill density"
ui_sync
ui_expect_new "Processes settings field fill_density at" "the search finds the field"
ui_step "the field"                        ui_click_logged "Processes settings field fill_density"
ui_key ctrl+a
xdotool type --delay 40 "25"
ui_sync
ui_mark
ui_key Return
ui_expect_new "Profile Standard (design) fill_density = 25 %" "Enter saved it"
ui_expect_new "Computing bed plan started" "the bed is planned again"
# The plan's own work done, its sleep running; then no ui_step, which would
# wait for the plan's end.
sleep 0.5
ui_click_logged "Processes copy_to"
ui_expect_new "Profile copied to user: Standard" "copied to My library while the plan ran"
ui_expect_new "Computing bed plan: gives way after " "the plan gave way to the copy"
ui_expect_new "3D Print bed face: Body1: " "Bed Face shows the plan's answer in the end"
ui_sync
ui_crashed && ui_fail "crashed after Copy to during the bed plan"
during=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
  sed -n '/^Computing save_to_print_library started/,/^Computing save_to_print_library done in/p' |
  grep -F "3D Print bed face: ")
[ -z "$during" ] || ui_fail "the plan's answer was shown during the copy's job: $during"
grep -q "The document was read while a job computes it" "$UI_LOG" && ui_fail "the document was read during the copy"
echo "ok   the plan's answer came after the copy's job"

ui_finish "UI print settings"
