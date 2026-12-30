#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/build app/MainWindow.cpp app/MainWindowContextMenu.cpp tools/cli core/model-base/src/properties.rs core/model/src/document/properties.rs core/model-api/src/properties.rs
# check-all sources: app/files/MainWindowFiles.cpp core/model-commands/src/document/design_summary.rs core/model/src/file core/model-leaves/src/file core/model-api/src/design_properties.rs
# check-all sources: core/model/src/document/property_references.rs
# Property Sets (mitcad#496) through the real UI, on a design with a
# component Wall placed twice (Wall:1, Wall:2) holding the body Panel, and
# an own type FireRating (EI30 / EI60 / EI90):
#   - File › Design Properties… (mitcad#1088) sets Title and Author: one
#     command; Property Sets (nothing selected) shows them on the root as
#     its set Summary; the file, written by mitcad-cli without statistics,
#     shows them unknown, and Save writes them, Created still unknown.
#   - Several rows of the root's set Batch (mitcad#7004): Shift+click selects
#     three, Delete removes them in one step and one Undo brings them back; a
#     value typed on one of two rows (Ctrl+click) sets both, or none when the
#     own type of one does not allow it; Type… and Decimals… of the row menu
#     set both.
#   - The browser's menu of Wall:1 opens Property Sets with the occurrence's
#     and the component's levels: Wall:1 overrides the component's Mark,
#     and shows its FireRating as inherited.
#   - Wall:1's Mark removed together with two inherited rows and an empty
#     standing one: those stay, and the message says how many and why
#     (mitcad#7219); one Undo brings the Mark back.
#   - The component's Mark edited in place (W-20); FireRating picked from
#     its own type's values (EI60), as a choice.
#   - The component's standing Part number and Description rows (empty,
#     mitcad#2138): the Part number typed in place is stored, the empty
#     Description is not.
#   - A value that refers to a parameter (mitcad#4504): stored as written,
#     shown filled in, edited again as written; one that names nothing
#     stays as written, with a warning.
#   - The body's menu shows the body's level too: an imported value (ifc)
#     edited shows that it differs from its source; the computed volume is
#     listed, read-only, and never saved.
#   - The window's title names what it was opened for, the root, Wall:1 and
#     the body (mitcad#7662): not another row selected in the Browser, and
#     the body's new name after a rename and its Undo.
#   - Find in Design searches by property: FireRating = EI60 finds both
#     occurrences, Mark = W-13 only Wall:1.
#   - The Bill of Materials takes Mark and FireRating as columns.
#   - The design file keeps the edited values and no computed one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-property-sets-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-property-sets.XXXXXX)
FILE=$WORK/design.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Wall (C1, O1): Sketch1 (F1) 20 x 20 and Extrude1 (F2) 10 up: Panel
# (F2.b0); Wall:2 (O2) a copy. FireRating on the component, Mark on the
# component and Wall:1's own over it, an imported Reference on the body.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "create_component", "name": "Wall"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F2.b0", "name": "Panel"},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "copy_occurrence", "occurrence": "Wall:1", "transform": {"translation": [60, 0, 0]}},
  {"cmd": "define_property_type", "name": "FireRating", "base": "text",
   "values": ["EI30", "EI60", "EI90"], "description": "Fire resistance class"},
  {"cmd": "set_property", "owner": "C1", "set": "Pset_WallCommon", "key": "FireRating",
   "type": "FireRating", "value": "EI30"},
  {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Mark", "value": "W-12"},
  {"cmd": "set_property", "owner": "O1", "set": "Identity", "key": "Mark", "value": "W-13"},
  {"cmd": "set_property", "owner": "C0", "set": "Batch", "key": "Alpha", "value": "1"},
  {"cmd": "set_property", "owner": "C0", "set": "Batch", "key": "Bravo", "value": "1"},
  {"cmd": "set_property", "owner": "C0", "set": "Batch", "key": "Charlie", "value": "1"},
  {"cmd": "set_property", "owner": "C0", "set": "Batch", "key": "Delta", "value": "1"},
  {"cmd": "set_property", "owner": "C0", "set": "Batch", "key": "Rating", "type": "FireRating", "value": "EI30"},
  {"cmd": "set_property", "owner": "F2.b0", "set": "Identity", "key": "Reference", "value": "R-1",
   "source": "ifc"},
  {"cmd": "add_parameter", "name": "WallHeight", "value": "10 mm"},
  {"cmd": "set_property", "owner": "C1", "set": "Dimensions", "key": "Height", "value": "H0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# expect_file filter expected description: a jq filter on the saved file.
expect_file() {
  local actual
  actual=$(jq -c "$1" "$FILE") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# edit_value "level set/key" text: double-click a value, replace it, Enter.
edit_value() {
  ui_focus_dialog '^Property Sets of '
  ui_double_click_logged "Property sets $1 value"
  ui_sync
  ui_key ctrl+a
  xdotool type --delay 40 "$2"
  ui_key Return
}

# click_with key "level set/key": a click on a value with ctrl or shift held.
click_with() {
  local at
  at=$(ui_logged_at "Property sets $2 value") || ui_failed_within "$at"
  xdotool mousemove $at keydown "$1" click 1 keyup "$1"
}

# focus_titled "title": the dialog with exactly this title (the window search
# of ui_focus_dialog does not tell capitals from small letters).
focus_titled() {
  ui_focus_dialog "^$1\$"
  [ "$UI_DIALOG_TITLE" = "$1" ] || ui_fail "the dialog's title is '$UI_DIALOG_TITLE', expected '$1'"
  echo "ok   the dialog's title is $1"
}

# search "text": the Find in Design window's field.
search() {
  ui_focus_dialog '^Find in Design$'
  ui_click_logged "Find in Design field"
  ui_type_text "$1"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Wall:1 at" "the browser lists Wall:1"

echo "--- Design Properties: the summary on the root (mitcad#1088)"
ui_mark
ui_step "Design Properties (search)"     ui_command "Design Properties"
ui_expect_new "Design Properties opened: Created unknown, Last saved unknown, Last saved by unknown, Last saved with unknown" \
  "a file saved without statistics: nothing known of them"
ui_focus_dialog '^Design Properties$'
ui_step "Title"                          ui_type_field "Design Properties" "Wall study"
ui_step "to Author (Tab, Tab)"           ui_key Tab Tab
ui_step "Author"                         ui_type_field "Design Properties" "A. Maker"
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Design Properties set: Title, Author" "one command with the two fields"
ui_focus_main
ui_mark
ui_step "Property Sets (search)"         ui_command "Property Sets"
ui_expect_new "Property Sets opened for C0" "the design's (the root's), nothing selected"
ui_expect_new "Property sets row: component Summary/Title = Wall study (user)" "the Title on the root"
ui_expect_new "Property sets row: component Summary/Author = A. Maker (user)" "the Author on the root"

echo "--- Several rows: removed, set, and none when one refuses (mitcad#7004)"
focus_titled "Property Sets of Root"
ui_mark
ui_step "click Alpha"                    ui_click_logged "Property sets component Batch/Alpha value"
ui_step "Shift+click Charlie"            click_with shift "component Batch/Charlie"
ui_expect_new "Property sets selected: 3 properties" "the range is selected"
ui_step "Delete"                         ui_key Delete
ui_expect_new "Properties removed (3): component Batch/Alpha, component Batch/Bravo, component Batch/Charlie" \
  "all three removed"
ui_focus_main
ui_mark
ui_step "one Undo (Ctrl+Z)"              ui_key ctrl+z
ui_expect_new "Property sets row: component Batch/Alpha = 1 (user)" "Alpha is back"
ui_expect_new "Property sets row: component Batch/Bravo = 1 (user)" "and Bravo"
ui_expect_new "Property sets row: component Batch/Charlie = 1 (user)" "and Charlie"
ui_mark
ui_step "click Alpha"                    ui_click_logged "Property sets component Batch/Alpha value"
ui_step "Ctrl+click Delta"               click_with ctrl "component Batch/Delta"
ui_expect_new "Property sets selected: 2 properties" "two rows apart are selected"
ui_step "Alpha = 7, for both"            edit_value "component Batch/Alpha" "7"
ui_expect_new "Properties set: 7 (2): component Batch/Alpha, component Batch/Delta" "one value on both"
ui_expect_new "Property sets row: component Batch/Delta = 7 (user)" "Delta has it too"
ui_focus_main
ui_mark
ui_step "one Undo (Ctrl+Z)"              ui_key ctrl+z
ui_expect_new "Property sets row: component Batch/Alpha = 1 (user)" "Alpha as before"
ui_expect_new "Property sets row: component Batch/Delta = 1 (user)" "and Delta"
ui_mark
ui_step "click Bravo"                    ui_click_logged "Property sets component Batch/Bravo value"
ui_step "Ctrl+click Rating"              click_with ctrl "component Batch/Rating"
ui_expect_new "Property sets selected: 2 properties" "Bravo and Rating are selected"
ui_step "Bravo = 7, refused by Rating"   edit_value "component Batch/Bravo" "7"
ui_expect_new "Properties set: 7 refused, none changed: component Batch/Rating: FireRating allows EI30, EI60, EI90" \
  "the own type of one row refuses it for both"
ui_step "click Alpha"                    ui_click_logged "Property sets component Batch/Alpha value"
ui_mark
ui_step "Ctrl+click Delta"               click_with ctrl "component Batch/Delta"
ui_expect_new "Property sets selected: 2 properties" "Alpha and Delta are selected"
ui_step "right-click Alpha"              ui_click_logged "Property sets component Batch/Alpha value" 3
ui_expect_new "Context menu: Decimals… | Type… | Remove" "the rows' menu"
ui_step "choose Type…"                   ui_menu_choose "Type…"
ui_expect_new "Property type dialog opened for 2 properties" "one dialog for both"
focus_titled "Type of 2 Properties"
ui_step "Number (after Text and Integer)" ui_key Down Down Return
ui_expect_new "Properties type: number (2): component Batch/Alpha, component Batch/Delta" "both are numbers"
ui_focus_dialog '^Property Sets of '
ui_mark
ui_step "right-click Alpha"              ui_click_logged "Property sets component Batch/Alpha value" 3
ui_expect_new "Context menu: Decimals… | Type… | Remove" "the rows' menu, the two still selected"
ui_step "choose Decimals…"               ui_menu_choose "Decimals…"
ui_expect_new "Property decimals dialog opened for 2 properties" "one dialog for both"
focus_titled "Decimals of 2 Properties"
ui_step "2 (after Automatic, 0 and 1)"   ui_key Down Down Down Return
ui_expect_new "Properties decimals: 2 (2): component Batch/Alpha, component Batch/Delta" "decimals on both"
ui_expect_new "Property sets row: component Batch/Delta = 1.00 (user) decimals 2" "Delta shows them"
ui_focus_dialog '^Property Sets of '
ui_step "close"                          ui_click_logged "Property sets close"
ui_focus_main

echo "--- The occurrence's and the component's levels"
ui_mark
ui_step "right-click Wall:1"             ui_click_logged "Browser Root/Wall:1" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."        ui_menu_choose "Property Sets..."
ui_expect_new "Property Sets opened for O1" "the window opened for Wall:1"
ui_expect_new "Property sets of Occurrence Wall:1, Component Wall:" "the occurrence's and the component's levels"
ui_expect_new "Property sets row: occurrence Identity/Mark = W-13 (user, overrides)" \
  "Wall:1's own Mark over the component's"
ui_expect_new "Property sets row: occurrence Pset_WallCommon/FireRating = EI30 (user, inherited)" \
  "the component's FireRating, inherited"
ui_expect_new "Property sets row: component Identity/Mark = W-12 (user)" "the component's Mark"
ui_expect_new "Property sets component Identity/Mark value at" "its cells are logged"
ui_expect_new "Property sets row: component Identity/Part number =  ()" \
  "the component's standing Part number row, empty, nothing stored (mitcad#2138)"
ui_expect_new "Property sets row: component Identity/Description =  ()" "and its Description row"

echo "--- A row that can be removed together with rows that stay (mitcad#7219)"
focus_titled "Property Sets of Wall:1"
ui_mark
ui_step "click Wall:1's Mark"            ui_click_logged "Property sets occurrence Identity/Mark value"
ui_step "Ctrl+click its FireRating"      click_with ctrl "occurrence Pset_WallCommon/FireRating"
ui_step "Ctrl+click its Height"          click_with ctrl "occurrence Dimensions/Height"
ui_step "Ctrl+click the Part number"     click_with ctrl "component Identity/Part number"
ui_expect_new "Property sets selected: 4 properties" "one stored, two inherited and one empty row are selected"
ui_step "Delete"                         ui_key Delete
ui_expect_new "Removed property occurrence Identity/Mark" "Wall:1's own Mark is removed"
ui_expect_new "Property sets message: Not removed: 2 inherited from the component, 1 with no value stored." \
  "the message counts the rows that stay, with the reason"
ui_expect_new "Property sets row: occurrence Identity/Mark = W-12 (user, inherited)" \
  "Wall:1 inherits the component's Mark"
ui_focus_main
ui_mark
ui_step "one Undo (Ctrl+Z)"              ui_key ctrl+z
ui_expect_new "Property sets row: occurrence Identity/Mark = W-13 (user, overrides)" "Wall:1's own Mark is back"

echo "--- A value edited in place"
ui_mark
ui_step "Mark = W-20"                    edit_value "component Identity/Mark" "W-20"
ui_expect_new "Property component Identity/Mark set: W-20" "the edit is a model command"
ui_expect_new "Property sets row: component Identity/Mark = W-20 (user)" "the component's Mark is W-20"
ui_expect_new "Property sets row: occurrence Identity/Mark = W-13 (user, overrides)" "Wall:1 keeps its own"

echo "--- The standing Part number typed in place (mitcad#2138)"
ui_mark
ui_step "Part number = WP-100"           edit_value "component Identity/Part number" "WP-100"
ui_expect_new "Property component Identity/Part number set: WP-100" "the standing row's edit is a model command"
ui_expect_new "Property sets row: component Identity/Part number = WP-100 (user)" "stored, in its own row"
ui_expect_new "Property sets row: component Identity/Description =  ()" "the Description still stands empty"

echo "--- A value that refers to a parameter, shown filled in (mitcad#4504)"
# Wall:1's own Height over the component's: its row stays near the top of
# the window, the component's further down out of view by now.
ui_mark
ui_step "Height = {param:WallHeight}"    edit_value "occurrence Dimensions/Height" "{param:WallHeight}"
ui_expect_new "Property occurrence Dimensions/Height set: {param:WallHeight}" "stored as written"
ui_expect_new "Property sets row: occurrence Dimensions/Height = 10 mm (user, overrides) written {param:WallHeight}" \
  "shown filled in, the text as written beside it"
# (Its cell stays where it was logged: the layout is logged only when it
# changes.)
ui_mark
ui_focus_dialog '^Property Sets of '
ui_step "edit it again"                  ui_double_click_logged "Property sets occurrence Dimensions/Height value"
ui_expect_new "Property sets editing as written: {param:WallHeight}" "edited as written, not as filled in"
ui_step "leave it (Escape)"              ui_key Escape
ui_mark
ui_step "Height = {param:Nothing}"       edit_value "occurrence Dimensions/Height" "{param:Nothing}"
ui_expect_new "Property sets row: occurrence Dimensions/Height = {param:Nothing} (user, overrides) written {param:Nothing}, missing" \
  "a name that names nothing stays as written, with a warning"

echo "--- An own type's value picked as a choice"
ui_mark
ui_focus_dialog '^Property Sets of '
ui_step "double-click FireRating"        ui_double_click_logged "Property sets component Pset_WallCommon/FireRating value"
ui_expect_new "Editing property component Pset_WallCommon/FireRating as a choice: EI30 | EI60 | EI90" \
  "the own type's values offered"
ui_expect_new "Property sets choice at" "the choice is logged"
ui_step "pick EI60"                      ui_choose "Property sets choice" 1
ui_expect_new "Property component Pset_WallCommon/FireRating chosen: EI60" "EI60 chosen"
ui_expect_new "Property sets row: occurrence Pset_WallCommon/FireRating = EI60 (user, inherited)" \
  "Wall:1 inherits it"

echo "--- The body's level: an imported value edited, a computed one"
ui_mark
ui_focus_main
ui_step "right-click Panel in Wall:1"    ui_click_logged "Browser Root/Wall:1/Bodies/Panel" 3
ui_expect_new "Context menu: " "its menu opened"
ui_step "choose Property Sets..."        ui_menu_choose "Property Sets..."
# A body's level is titled by its name alone (mitcad#655).
ui_expect_new "Property sets of Panel, Occurrence Wall:1, Component Wall:" "the body's level first"
ui_expect_new "Property sets row: body Identity/Reference = R-1 (ifc)" "the imported value with its source"
ui_expect_new "Property sets row: body Computed/Volume = 4000 mm^3 (computed)" "the computed volume, read-only"
focus_titled "Property Sets of Panel in Wall:1"

echo "--- The title follows a rename, not the Browser's selection (mitcad#7662)"
ui_focus_main
ui_mark
ui_step "click Wall:2"                   ui_click_logged "Browser Root/Wall:2"
ui_expect_new "Browser selected: Root/Wall:2" "another component is selected"
focus_titled "Property Sets of Panel in Wall:1"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Property sets of "; then
  ui_fail "the window shows another object after a click in the Browser"
fi
echo "ok   the window still shows the body"
ui_focus_main
ui_mark
ui_step "click Panel in Wall:1"          ui_click_logged "Browser Root/Wall:1/Bodies/Panel"
ui_step "F2"                             ui_key F2
ui_expect_new "Renaming Root/Wall:1/Bodies/Panel" "its row is renamed in place"
ui_key ctrl+a
xdotool type --delay 40 "Slab"
ui_key Return
ui_expect_new "Renamed Panel to Slab" "the body is Slab"
focus_titled "Property Sets of Slab in Wall:1"
ui_focus_main
ui_step "Undo (Ctrl+Z)"                  ui_key ctrl+z
focus_titled "Property Sets of Panel in Wall:1"
ui_mark
ui_step "Reference = R-2"                edit_value "body Identity/Reference" "R-2"
ui_expect_new "Property body Identity/Reference set: R-2" "the imported value edited"
ui_expect_new "Property sets row: body Identity/Reference = R-2 (ifc, edited)" "it shows that it differs from its source"
ui_step "close"                          ui_click_logged "Property sets close"

echo "--- Find in Design by property"
ui_focus_main
ui_mark
ui_step "Find in Design"                 ui_command "Find in Design"
ui_expect_new "Find in Design opened" "the window opened"
ui_mark
search "FireRating = EI60"
ui_expect_new "Find in Design found: 0 bodies, 2 components" "both occurrences inherit EI60"
ui_mark
search "Mark = W-13"
ui_expect_new "Find in Design found: 0 bodies, 1 component" "only Wall:1 has W-13"
ui_mark
search "Reference ~ r-"
ui_expect_new "Find in Design found: 2 bodies, 0 components" "the body in both places"
ui_focus_dialog '^Find in Design$'
ui_key Escape

echo "--- The Bill of Materials' property columns"
ui_focus_main
ui_mark
ui_step "Bill of Materials (command search)"    ui_command "Bill of Materials"
ui_focus_dialog '^Bill of Materials$'
ui_expect_new "Parts list columns at" "the columns field is logged"
ui_type_in "Parts list columns" "Mark, FireRating"
ui_key Return
ui_expect_new "Build parts list columns: Mark, FireRating" "two property columns"
ui_expect_new "Build parts list row: Wall: W-20 | EI60" "the component's values in them"
ui_focus_dialog '^Bill of Materials$'
ui_key Escape

echo "--- The design file: the edited values, no computed one"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file '[.properties[] | select(.owner == "C1") | .sets[] | select(.name == "Identity") | .properties[0].value]' \
  '["W-20"]' "the component's Mark saved"
expect_file '[.properties[] | select(.owner == "C1") | .sets[] | select(.name == "Identity") | .properties[] | .key]' \
  '["Mark","Part number"]' "the typed Part number saved, the empty Description not (mitcad#2138)"
expect_file '[.properties[] | select(.owner == "F2.b0") | .sets[0].properties[0] | [.value, .source, .imported]]' \
  '[["R-2","ifc","R-1"]]' "the body's Reference with its source's value"
expect_file '[.properties[].sets[].name] | index("Computed")' 'null' "no computed set in the file"
expect_file '.property_types[0].values' '["EI30","EI60","EI90"]' "the own type saved"
expect_file '[.properties[] | select(.owner == "C0") | .sets[] | select(.name == "Summary") | .properties[] | [.key, .value]]' \
  '[["Title","Wall study"],["Author","A. Maker"]]' "Design Properties' summary saved on the root"
expect_file '[.properties[] | select(.owner == "C0") | .sets[] | select(.name == "Batch") | .properties[] | [.key, (.value == 1), (.value == "1")]]' \
  '[["Alpha",true,false],["Bravo",false,true],["Charlie",false,true],["Delta",true,false],["Rating",false,false]]' \
  "Alpha and Delta are numbers, the refused value set on neither row (mitcad#7004)"
# The file mitcad-cli wrote had no statistics: Save writes the last save,
# its creation stays unknown (mitcad#1088).
expect_file '.statistics | [has("created"), has("last_saved"), (.last_saved_with | startswith("MitCad "))]' \
  '[false,true,true]' "the statistics written, created unknown"

ui_finish "UI property sets test"
