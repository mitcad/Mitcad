#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/framework/NoteRow.cpp app/framework/CommandPanel.cpp app/browser app/files
# check-all sources: app/MainWindowContextMenu.cpp core/model core/3mf tools/cli
# Materials and Property Sets with print settings (mitcad#640, mitcad#655)
# through the real UI, on a design of two boxes with a printer and the
# process Standard at 25 % infill, made by mitcad-cli (Send to Slicer and
# the Processes manager: tools/ui-print-settings-test.sh):
#   1. Edit Materials: Duplicate of PLA, This design chosen, makes the
#      user's own copy in this design (Copy to offered), its name and its nozzle temperature
#      typed; the Material tool (Material ▸ More… of Body1) assigns it.
#   2. Property Sets of a body: the effective print settings by category
#      with their source, a summary; the pencil of Own settings opens
#      Body1's own settings in the settings form, where Walls typed is the
#      body's own (Source: Body1) and its ↺ clears it. On the design's
#      Property Sets a right click on Process's ↺ runs nothing, and the
#      next left click on Material opens Materials on the material, to
#      edit it (mitcad#761; assigning is the Material tool's, mitcad#1059). In a
#      narrower window the pencils of Printer, Process, Material and Own
#      settings lie inside the Value column, after the names as shown;
#      Material's pencil opens Materials, Process's the Processes manager
#      and no drop-down; Process's drop-down closed with Escape ends its
#      editor, and a second process made there (New › Process, undone after)
#      leaves Standard to choose: it is set and ends the editor (mitcad#827).
#   3. Property Sets of Body2, which prints 100 % infill in Gyroid from the
#      start (mitcad#7761): nothing is changed and the pattern's row warns.
#      100 % typed in Own settings sets Rectilinear with it and grays Gyroid
#      in the list of the patterns; one undo takes both back. Concentric
#      stays. (Add..., and a body in an occurrence:
#      tools/ui-property-sets-nested-infill-test.sh.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-settings-properties-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-print-settings-properties.XXXXXX)
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
FILE=$WORK/boxes.mitcad
# The user's library of materials and profiles in the test's own folder.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library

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

# The design: a 20 mm box at the origin (Body1) and one beside it, a
# printer with a long name and the process Standard, both the design's, a
# material of the design's own that no body has, and Body2 at 100 % infill
# in Gyroid, which does not work at it.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [30, -10],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "create_print_profile", "kind": "printer", "name": "Bench X 0.4 nozzle",
   "values": {"bed_shape": [[0, 0], [256, 0], [256, 256], [0, 256]], "max_print_height": 250,
              "nozzle_diameter": 0.4}},
  {"cmd": "create_print_profile", "kind": "process", "name": "Standard",
   "values": {"layer_height": 0.2, "perimeters": 3, "fill_density": 25}},
  {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
   "value": "bench-x-0-4-nozzle"},
  {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile", "value": "standard"},
  {"cmd": "create_material", "id": "plate-pla", "name": "Plate PLA", "based_on": "pla"},
  {"cmd": "set_property", "owner": "F2.b0", "set": "Print Process", "key": "fill_pattern", "value": "gyroid"},
  {"cmd": "set_property", "owner": "F2.b0", "set": "Print Process", "key": "fill_density", "value": 100}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# value_column: the Value column of Property Sets as last logged, "from to"
# in the main window's coordinates (mitcad#827).
value_column() {
  grep -F "Property sets value column from " "$UI_LOG" | tail -1 |
    sed -n 's/.* from \(-\{0,1\}[0-9]*\) to \(-\{0,1\}[0-9]*\)$/\1 \2/p'
}

# expect_in_value_column "logged name" description: the glyph last logged
# under that name lies whole inside the Value column (mitcad#827).
expect_in_value_column() {
  local from to px
  read -r from to <<< "$(value_column)"
  px=$(grep -F "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at \(-\{0,1\}[0-9]*\),.*/\1/p')
  [ -n "$from" ] && [ -n "$to" ] && [ -n "$px" ] || ui_fail "$2: no place of '$1' or of the Value column logged"
  [ $((px - 8)) -ge "$from" ] && [ $((px + 8)) -le "$to" ] ||
    ui_fail "$2: '$1' at x $px lies outside the Value column ($from to $to)"
  echo "ok   $2"
}

# type_ahead_to "word" "logged name" since: Property Sets' type-ahead to the
# row of that word, typed afresh until the row's place ("<logged name> at")
# is logged after line `since` of the log, up to three tries (mitcad#2189).
# Qt joins the keys into one search only while the app reads each within
# 400 ms of the one before; under a full check's load it read one later
# than that, the search started again in the middle of the word and the
# row was never reached. A try after the first waits that long first, so
# that its word starts afresh. A row in sight from the start was logged
# then, with the others.
type_ahead_to() {
  local attempt
  for attempt in 1 2 3; do
    if [ "$attempt" != 1 ]; then
      echo "note: the type-ahead missed '$1': typed again"
      sleep 0.5
    fi
    ui_step "go to $1 (type-ahead, try $attempt)" xdotool type --delay 40 "$1"
    ui_sync
    if grep -qF -- "$2 at " < <(tail -n +$(($3 + 1)) "$UI_LOG"); then
      echo "ok   the type-ahead reached '$1'"
      return
    fi
  done
  UI_MARK=$3
  ui_expect_new "$2 at " "the type-ahead reached '$1' in the end"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Body F2.b0 at" "the boxes are in the view"

echo "--- 1. Materials: Duplicate of PLA in this design, its name and nozzle temperature; Material… assigns it"
ui_mark
ui_command "Edit Materials"
ui_expect_new "Materials opened" "the window opened"
ui_expect_new "Materials row: fdm_plastics/pla PLA Plastic (mitcad)" "PLA is Mitcad's own"
ui_expect_new "Materials row: metals/steel Steel (mitcad)" "Steel is listed by its class, a metal"
ui_expect_new "Materials groups: This design " "the materials grouped by place (mitcad#1135)"
ui_expect_new "Materials search at" "the search above the list"
ui_focus_dialog '^Materials$'
# The search across the places: Built-in, the last group, in sight.
ui_mark
ui_step "search 'PLA Plastic'"             ui_click_logged "Materials search"
xdotool type --delay 40 "PLA Plastic"
ui_expect_new "Materials search: PLA Plastic, " "the list shows the matches"
ui_expect_new "Materials mitcad item PLA Plastic at" "Built-in's PLA has its place"
ui_mark
ui_step "PLA"                              ui_click_logged "Materials mitcad item PLA Plastic"
ui_expect_new "Material selected: PLA Plastic (mitcad)" "PLA is selected"
ui_step "Duplicate"                        ui_click_logged "Materials duplicate"
ui_expect_new "Materials duplicate menu: This design | My library" "Duplicate asks where, This design first"
ui_key Down Return
ui_expect_new "Material duplicated: PLA Plastic as " "the user's own copy in this design"
ui_expect_new "Materials copy_to at" "Copy to for the copy"
ui_sync
ui_mark
xdotool type --delay 40 "Bench PLA"
ui_key Return
ui_expect_new "name = Bench PLA" "Enter renamed it"
ui_expect_new "Materials row: " "the list again"
ui_expect_new "Materials settings tab filament at" "the print tabs beside General"
ui_mark
ui_step "the Filament tab"                 ui_click_logged "Materials settings tab filament"
ui_expect_new "Materials settings search at" "Search settings on a print tab, the window's one search"
ui_mark
ui_step "search 'nozzle'"                  ui_click_logged "Materials settings search"
xdotool type --delay 40 "temperature"
ui_sync
ui_expect_new "Materials settings field temperature at" "the search finds the nozzle temperature"
ui_step "the field (Slicer default)"       ui_click_logged "Materials settings field temperature"
ui_sync
ui_key ctrl+a
xdotool type --delay 40 "215"
ui_key Return
ui_expect_new "Material Bench PLA (design) temperature = 215" "Enter saved it"
ui_step "close"                            ui_click_logged "Materials close"
ui_focus_main
ui_mark
ui_step "right-click Body1"                ui_click_logged "Browser Root/Bodies/Body1" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Material > More..."     ui_menu_choose "Material" "More..."
ui_expect_new "Material tool for bodies F1.b0" "the Material tool for Body1 (mitcad#1059)"
ui_step "the picker: Bench PLA"            ui_picker_choose "Panel Material input material" "Material picker" "Bench PLA"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "set for 1 body(ies), appearance replace" "assigned, one undo step"

echo "--- 2. Property Sets: a body's print settings as a summary; Own settings opens its own values"
ui_mark
ui_step "right-click Body1"                ui_click_logged "Browser Root/Bodies/Body1" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."          ui_menu_choose "Property Sets..."
ui_expect_new "Property sets row: print Print Process/layer_height = 0.2 mm (profile Standard" \
  "the layer height with its plain name, from the root's profile"
ui_expect_new "Property sets row: print Print Process/fill_density = 25 % (profile Standard" \
  "and its infill density"
ui_expect_new "Property sets row: print Print Filament/material = Bench PLA" "the filament from the body's material"
ui_expect_new "Property sets row: print Print Process/own_settings = None" "Body1 has no own process values yet"
# The print rows are below the levels, out of sight where the window is
# short: the table's type-ahead goes to the Own settings row, which brings
# its pencil into view. Where the rows fit, the pencil was logged with the
# others when the window opened (since the mark of the right-click).
ui_focus_dialog '^Property Sets of '
type_ahead_to "Own settings" "Property sets print Print Process/own_settings edit" "$UI_MARK"
expect_in_value_column "Property sets print Print Process/own_settings edit" "Own settings' pencil in the Value column"
ui_mark
ui_step "Own settings' pencil"             ui_click_logged "Property sets print Print Process/own_settings edit"
ui_expect_new "Own settings opened: Body1 · Own settings" "Body1's own process settings in the settings form"
ui_expect_new "Own settings search at" "the form's search"
ui_focus_dialog ' Own settings$'
ui_mark
ui_step "search 'walls'"                   ui_click_logged "Own settings search"
xdotool type --delay 40 "walls"
ui_sync
ui_expect_new "Own settings field perimeters at" "the search finds Walls"
ui_step "the field"                        ui_click_logged "Own settings field perimeters"
ui_key ctrl+a
xdotool type --delay 40 "5"
ui_key Return
ui_expect_new "Own setting F1.b0 perimeters = 5" "the body's own value, one model command"
ui_expect_new "Property sets row: print Print Process/perimeters = 5 (body Body1)" "Property Sets sums it up"
ui_expect_new "Own settings clear perimeters at" "↺ beside it"
save
expect_file '[.properties[] | select(.owner == "F1.b0") | .sets[0].properties[0] | [.key, .value]]' \
  '[["perimeters",5]]' "the file keeps the body's own walls"
ui_focus_dialog ' Own settings$'
ui_mark
ui_step "↺"                                ui_click_logged "Own settings clear perimeters"
ui_expect_new "Own setting F1.b0 perimeters = cleared" "cleared"
ui_expect_new "Property sets row: print Print Process/perimeters = 3 (profile Standard" "the profile's again"
ui_step "close"                            ui_click_logged "Own settings close"
ui_focus_dialog '^Property Sets of '
ui_step "close"                            ui_click_logged "Property sets close"
ui_focus_main

echo "--- 2b. Property Sets of the design: a right click on Process's ↺ does nothing (mitcad#761)"
ui_mark
opened=$UI_MARK # the dialog's places are logged from here
ui_step "right-click the top row"          ui_click_logged "Browser Root" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."          ui_menu_choose "Property Sets..."
ui_expect_new "Property sets row: print Print Process/profile = Standard (chosen on" \
  "the design's own process choice"
ui_focus_dialog '^Property Sets of '
# A Value column of about 150 pixels elides the printer's long name: the
# pencils follow the name as shown and stay inside the column (mitcad#827).
read -r from to <<< "$(value_column)"
[ -n "$from" ] && [ -n "$to" ] || ui_fail "the Value column's place is not logged"
if [ $((to - from)) -gt 150 ]; then
  dialog=$(xdotool search --onlyvisible --name '^Property Sets of ' | head -1)
  width=$(xdotool getwindowgeometry --shell "$dialog" | sed -n 's/^WIDTH=//p')
  height=$(xdotool getwindowgeometry --shell "$dialog" | sed -n 's/^HEIGHT=//p')
  ui_mark
  ui_step "a narrower window"              xdotool windowsize "$dialog" $((width - (to - from - 150) * UI_SCALE)) "$height"
  ui_sync
  ui_expect_new "Property sets value column from " "the places logged again"
fi
ui_mark
ui_step "go to Printer (type-ahead)"       xdotool type --delay 40 "Printer"
ui_sync
ui_expect_log "Property sets print Print Printer/profile edit at" "the pencil after the design's printer"
expect_in_value_column "Property sets print Print Printer/profile edit" "Printer's pencil in the Value column"
# The type-ahead's next word starts afresh.
sleep 0.5
# Below the levels, out of sight where the window is short: the type-ahead
# brings the Process row into view (its glyphs are logged again then).
ui_step "go to Process (type-ahead)"       xdotool type --delay 40 "Process"
ui_sync
ui_expect_log "Property sets print Print Process/profile clear at" "↺ after the design's process"
expect_in_value_column "Property sets print Print Process/profile edit" "Process's pencil in the Value column"
expect_in_value_column "Property sets print Print Process/profile clear" "Process's ↺ in the Value column"
ui_mark
ui_step "right-click ↺"                    ui_click_logged "Property sets print Print Process/profile clear" 3
ui_sync
# Nothing is to happen: a short wait for a stray reaction (and for the
# type-ahead's next word to start afresh).
sleep 0.5
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "Property sets print Print Process/profile clear$|Property .* cleared"; then
  ui_fail "a right click ran ↺: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "clear$|cleared" | head -3)"
fi
echo "ok   a right click on ↺ runs nothing"
# Logged since the dialog opened: again only where the type-ahead scrolled
# it into view, else where the dialog showed it at first.
type_ahead_to "Material" "Property sets print Print Filament/material value" "$opened"
ui_mark
ui_step "Material"                         ui_click_logged "Property sets print Print Filament/material value"
ui_expect_new "Materials opened" "the next left click opens Materials"
ui_expect_new "Materials close at" "Materials laid out"
ui_focus_dialog '^Materials$'
ui_step "close"                            ui_click_logged "Materials close"
ui_focus_dialog '^Property Sets of '
# Each pencil does its own action, where the log places it (mitcad#827).
expect_in_value_column "Property sets print Print Filament/material edit" "Material's pencil in the Value column"
ui_mark
ui_step "Material's pencil"                ui_click_logged "Property sets print Print Filament/material edit"
ui_expect_new "Property sets print Print Filament/material edit" "the pencil's click"
ui_expect_new "Materials opened" "Material's pencil opens Materials"
ui_focus_dialog '^Materials$'
ui_step "close"                            ui_click_logged "Materials close"
ui_focus_dialog '^Property Sets of '
sleep 0.5
ui_step "go to Process (type-ahead)"       xdotool type --delay 40 "Process"
ui_sync
ui_mark
ui_step "Process's pencil"                 ui_click_logged "Property sets print Print Process/profile edit"
ui_expect_new "Processes opened" "Process's pencil opens the Processes manager"
ui_expect_new "Profile selected: process Standard" "on the design's process"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Editing property print Print Process/profile"; then
  ui_fail "the pencil also opened the drop-down"
fi
echo "ok   the pencil opened no drop-down"
# A second process for the drop-down to offer: New › Process, the design's at once,
# one undo step.
ui_focus_dialog '^Processes$'
ui_mark
ui_step "New"                              ui_click_logged "Processes new"
ui_expect_new "Processes new menu: This design | My library" "New asks where, This design first"
ui_key Down Return
ui_expect_new "Profile created: process " "a second process in this design"
ui_expect_new "Profile shown: process " "the window shows it"
second=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Profile shown: process " | tail -1 |
  sed 's/.*Profile shown: process \(.*\) (design).*/\1/')
[ -n "$second" ] || ui_fail "no name of the second process"
ui_expect_new "Property sets row: print Print Process/profile = $second" "Property Sets shows it as the design's"
ui_focus_dialog '^Processes$'
ui_step "close"                            ui_click_logged "Processes close"
ui_focus_dialog '^Property Sets of '
ui_sync
# Process's drop-down (mitcad#827): closed without a change, the editor
# ends; another process chosen is set and ends it too.
ui_mark
ui_step "Process's value"                  ui_click_logged "Property sets print Print Process/profile value"
ui_expect_new "Property sets profile list: " "the drop-down of the processes"
ui_step "close the list (Esc)"             ui_key Escape
ui_expect_new "Property sets profile list closed" "closed without a change, the editor ends"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Property print Print Process/profile set: "; then
  ui_fail "closing the list set a process"
fi
echo "ok   and nothing was set"
list=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Property sets profile list: " | tail -1 |
  sed 's/.*Property sets profile list: //')
index=${list##*"(current "}
index=${index%")"}
mapfile -t processes < <(sed 's/ | /\n/g' <<< "${list% "(current "*}")
# The nearest process of another name, below the current one or above it.
step=0
for ((i = index + 1; i < ${#processes[@]}; i++)); do
  [ "${processes[$i]}" != "${processes[$index]}" ] && { step=$((i - index)); break; }
done
if [ "$step" -eq 0 ]; then
  for ((i = index - 1; i >= 0; i--)); do
    [ "${processes[$i]}" != "${processes[$index]}" ] && { step=$((i - index)); break; }
  done
fi
[ "$step" -ne 0 ] || ui_fail "no other process to choose: $list"
other=${processes[$((index + step))]}
ui_mark
ui_step "choose $other"                    ui_choose "Property sets print Print Process/profile value" "$step"
ui_expect_new "Property sets profile list closed" "the list closed, the editor ends"
ui_expect_new "Property print Print Process/profile set: $other" "the process chosen is set"
# Back to the design as it was: the choice and the second process.
ui_focus_main
ui_mark
ui_step "undo the choice"                  ui_key ctrl+z
ui_expect_new "Undo: " "the choice was one undo step"
ui_mark
ui_step "undo the second process"          ui_key ctrl+z
ui_expect_new "Undo: " "the second process was one undo step"
ui_focus_dialog '^Property Sets of '
ui_step "close"                            ui_click_logged "Property sets close"
ui_focus_main

echo "--- 3. Property Sets: 100 % infill keeps to patterns that work at it (mitcad#7761)"
PATTERN="Property sets row: print Print Process/fill_pattern"
DENSITY="Property sets row: print Print Process/fill_density"
ui_mark
opened=$UI_MARK
ui_step "right-click Body2"                ui_click_logged "Browser Root/Bodies/Body2" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."          ui_menu_choose "Property Sets..."
ui_expect_new "$DENSITY = 100 % (body Body2)" "Body2 prints 100 % infill"
ui_expect_new "$PATTERN = Gyroid (body Body2)" "opening it leaves its pattern"
ui_expect_new "$PATTERN warns: Gyroid does not work at 100 % infill." "the pattern's row warns"
ui_expect_new "Property sets close at" "the window laid out"
ui_focus_dialog '^Property Sets of '
# The keyboard may still be on Close, clicked above: a click on the first
# property, which only selects it, gives it to the table.
first=$(tail -n +$((opened + 1)) "$UI_LOG" | grep -E "Property sets body .* value at " |
  sed -n '1s/.*\(Property sets body .* value\) at .*/\1/p')
[ -n "$first" ] || ui_fail "no property of the body in sight"
ui_step "the first property"               ui_click_logged "$first"
ui_sync
# Own settings, 100 % cleared there first: the process's 25 % applies.
type_ahead_to "Own settings" "Property sets print Print Process/own_settings edit" "$opened"
ui_mark
ui_step "Own settings' pencil"             ui_click_logged "Property sets print Print Process/own_settings edit"
ui_expect_new "Own settings opened: Body2 · Own settings" "Body2's own settings"
ui_expect_new "Own settings search at" "the form's search"
ui_focus_dialog ' Own settings$'
ui_mark
# The window is the one opened for Body1 and keeps its search: "walls" is
# replaced.
ui_step "search 'sparse infill'"           ui_click_logged "Own settings search"
ui_key ctrl+a
xdotool type --delay 40 "sparse infill"
ui_sync
ui_expect_new "Own settings clear fill_density at" "the search finds the density, set on Body2"
ui_mark
ui_step "the density's ↺"                  ui_click_logged "Own settings clear fill_density"
ui_expect_new "Own setting F2.b0 fill_density = cleared" "cleared"
ui_expect_new "$DENSITY = 25 % (profile Standard" "the profile's density again"
ui_expect_new "$PATTERN = Gyroid (body Body2)" "with Gyroid"
ui_expect_none "$PATTERN warns: " "no warning below 100 %"
ui_mark
ui_step "the density: 100"                 ui_click_logged "Own settings field fill_density"
ui_key ctrl+a
xdotool type --delay 40 "100"
ui_key Return
ui_expect_new "Own setting F2.b0 fill_density = 100 %" "100 % typed"
ui_expect_new "Own settings note: Rectilinear is now the sparse infill pattern: Gyroid does not work at 100 % infill." \
  "Rectilinear is set with it and the window says so"
ui_expect_new "$PATTERN = Rectilinear (body Body2)" "Property Sets shows it"
ui_expect_new "Setting fill_pattern grayed: " "the pattern's list grays patterns"
grayed=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Setting fill_pattern grayed: " | tail -1)
case "$grayed" in
  *Rectilinear* | *Concentric*) ui_fail "a pattern that works is grayed: $grayed" ;;
  *Gyroid*) echo "ok   Gyroid is grayed, Rectilinear and Concentric are not" ;;
  *) ui_fail "Gyroid is not grayed: $grayed" ;;
esac
ui_focus_main
ui_mark
ui_step "undo"                             ui_key ctrl+z
ui_expect_new "$PATTERN = Gyroid (body Body2)" "one undo takes the pattern back"
ui_expect_new "$DENSITY = 25 % (profile Standard" "and the density"
ui_expect_new "Setting fill_pattern grayed: none" "the list grays none"
ui_focus_dialog ' Own settings$'
ui_mark
ui_step "choose Concentric"                ui_choose_text "Own settings field fill_pattern" "Concentric"
ui_expect_new "Own setting F2.b0 fill_pattern = Concentric" "Concentric chosen"
ui_mark
ui_step "the density: 100"                 ui_click_logged "Own settings field fill_density"
ui_key ctrl+a
xdotool type --delay 40 "100"
ui_key Return
ui_expect_new "Own setting F2.b0 fill_density = 100 %" "100 % typed"
ui_expect_new "$PATTERN = Concentric (body Body2)" "Concentric stays"
ui_expect_none "Own settings note: " "nothing is set with it"
ui_step "close"                            ui_click_logged "Own settings close"
ui_focus_dialog '^Property Sets of '
ui_step "close"                            ui_click_logged "Property sets close"
ui_focus_main

ui_finish "UI print settings: Materials and Property Sets"
