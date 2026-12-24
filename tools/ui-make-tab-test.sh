#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/MainWindowMake.cpp app/print/MakeBodyCard.cpp
# check-all sources: app/resources/layout/default.json
# check-all sources: app/browser/BrowserPanel.cpp app/MainWindowContextMenu.cpp app/commands/MeasureHistoryView.cpp
# check-all sources: app/MainWindowMeasurements.cpp app/MainWindowSheet.cpp app/files/MainWindowPrint.cpp
# check-all sources: core/model-api/src/body_notes.rs core/model-api/src/cut_sheets.rs core/model/src/document/annotations.rs tools/cli
# check-all sources: core/model-api/src/annotations.rs app/view/MeasurementOverlay.cpp app/framework/CommandSession.cpp
# check-all sources: app/print/PrintValueChoices.cpp app/print/PrintValuePicker.cpp app/MainWindowSelectionCreate.cpp
# check-all sources: app/framework/PickerComboBox.cpp app/browser/LibraryPicker.cpp app/print/ProfilePickerRows.cpp
# check-all sources: app/print/SlicerMaterialRows.cpp app/print/MaterialsDialog.cpp app/print/MaterialMenuChoices.cpp
# The Make workspace's tabs (mitcad#1049; 3D Print, Laser and CNC since
# the owner's split of 18.11.2026) through the real UI, in the Floating layout,
# then in the Docked one, on a design mitcad-cli makes: a sheet-metal
# plate with its flat pattern (Body1) and a 40 x 30 x 10 block with a
# counterbored hole (Body2) that sets Walls 5 of its own; the design prints
# with the printer Bench and the process Standard:
#   - The tabs Solid, Surface, Mesh, Sheet Parts, Assembly (mitcad#2690), Build
#     and Manage (mitcad#1975), 3D Print, Laser and CNC in the Make
#     workspace; the Solid tab's groups without the moved commands
#     (Modify without Edit Materials…, Assemble (again since mitcad#2859)
#     without Insert Component, Inspect without Remove Section Analysis, no
#     Sheet Parts, Surface or Render group).
#   - 3D Print's groups Printers and Prepare (every command a button),
#     Laser's Export, CNC's Setup, 2D Milling, 3D Milling, Turning and
#     Toolpath, and on each tab Materials (the Material tool, mitcad#1975),
#     Annotate and Inspect (the Solid tab's, mitcad#1975), with their menus
#     (CNC's commands listed, those that need a setup disabled,
#     mitcad#1013); the Manage tab's Materials group.
#   - Each moved command run from its new place: Edit Materials… (Manage
#     › Materials), Printers… and Processes… (mitcad#1135), Print Analysis,
#     Send to Slicer (once 3D Print) and Export Flat Pattern… (its DXF
#     written, from the Laser tab); Export Face as DXF… on Body2's top face
#     from the Laser tab's Export group and from the face's context menu,
#     each opening its panel with the face for its Outline (mitcad#5281)
#     and writing the body's outline along it (Body along the face).
#   - The Annotate group places each kind: Dimension (the counterbore's
#     diameter), Add Annotation… (mitcad#5780, was Note: its text typed, Ctrl+Enter its Add as Enter
#     starts a new line there since mitcad#6044; its preview before Add, the note
#     added where the preview was, mitcad#1097), Datum Label (A), Feature Control
#     Frame (its tolerance from Tolerance…), Hole Callout, Material Note
#     and Process Note (Printer: Bench / Process: Standard / Walls: 5). The
#     Measure panel measures: no Keep as Dimension any more.
#   - Body2 selected on the Make tab: the card shows its material and its
#     print settings with Walls 5 set on the body; Walls typed 3 in the
#     card is set on the body, and one Undo puts 5 back. On the Solid tab
#     there is no card. The Make section lies inside the selection card,
#     its frame whole, with the same margin on both sides (mitcad#1178; the
#     design has a process of a long name, which made it wider).
#   - Body1 selected on the Make tab (mitcad#1178): no Create row; no print
#     values of its own; Add Print Value… opens the picker, "Walls" typed
#     and Enter add the process's 2 walls to Body1 as a row with the
#     body's icon, its field focused, and the Browser marks Body1; 4 typed
#     there is set on the body; its remove button clears it (no row: the
#     process's Walls again), and one Undo puts 4 back.
#   - The Browser marks Body2 (its own Walls) on the Make tab, not Body1,
#     and nothing on the Solid tab.
#   - The card's Printer and Process pickers (mitcad#1239), on a second
#     design with the printer Bench but no printer or process chosen, and
#     My library with the processes Coarse @Alpha and Fine @Bench: the
#     rows Printer, Process, Material; the Printer picker lists Bench,
#     "Bench" typed and Enter make it the design's printer (the root's)
#     and Undo gives Slicer default again; chosen again, the Process
#     picker lists Bench's library process first, and choosing it sets it
#     on the body (copied into the design, one undo step); the Printer
#     picker's last row, Printers…, opens the Printers manager on Bench.
#   - The card's Material picker (mitcad#1411), on a box in a project
#     whose library has Project PETG, and My library with Shop TPU: the
#     picker on the design's default lists both under their headings (This
#     project, My library); Shop TPU chosen is the body's, copied into the
#     design (under This design then, the picker on it); one Undo takes both
#     back; Edit materials…, the picker's last row, opens the Materials
#     window for the body and changes nothing.
#   - Docked: the 3D Print, Laser and CNC tabs in the Make workspace of
#     the tab row's selector (mitcad#2082), 3D Print's groups.
# tools/ui-windows-make-tab-test.ps1 does the same in the Windows VM.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-make-tab-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-make-tab.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/make.json" << EOF
[
  {"cmd":"add_feature","def":{"type":"sheet_rules","thickness":1,"bend_radius":2,"allowance":{"type":"k_factor","k":0.4},"reference_side":"front","bend_relief":{"type":"rectangular","width":1,"depth":1},"corner_relief":{"type":"round","width":2,"depth":2}}},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F2","corner":[-40,0],"width":30,"height":20},
  {"cmd":"add_feature","def":{"type":"sheet_face","rules":"F1","profiles":[{"sketch":"F2","region":"$R"}]}},
  {"cmd":"set_flat_pattern","body":"F3.b0"},
  {"cmd":"sketch.create"},
  {"cmd":"sketch.add_rectangle","sketch":"F4","corner":[0,0],"width":40,"height":30},
  {"cmd":"add_feature","def":{"type":"extrude","profiles":[{"sketch":"F4","region":"$R"}],
    "extent":{"type":"distance","distance":10},"operation":"new_body"}},
  {"cmd":"add_feature","def":{"type":"hole",
    "placement":{"type":"face","body":"F5.b0","face":"F5:end($R)","points":[[20,15,10]]},
    "diameter":6.6,"extent":{"type":"through_all"},
    "kind":{"type":"counterbore","diameter":11,"depth":4}}},
  {"cmd":"create_print_profile","kind":"printer","name":"Bench","values":{"nozzle_diameter":0.4}},
  {"cmd":"create_print_profile","kind":"process","name":"Standard","values":{"layer_height":0.2,"perimeters":2}},
  {"cmd":"set_property","owner":"C0","set":"Print Printer","key":"profile","value":"bench"},
  {"cmd":"set_property","owner":"C0","set":"Print Process","key":"profile","value":"standard"},
  {"cmd":"set_property","owner":"F5.b0","set":"Print Process","key":"perimeters","value":5},
  {"cmd":"create_print_profile","kind":"process","name":"Fine detail 0.12 mm layers with extra walls and a slow outer wall","values":{"layer_height":0.12}}
]
EOF
"$CLI" run "$WORK/make.json" --save "$WORK/make.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
# The card's pickers (mitcad#1239): a box with the printer Bench in the
# design, none chosen, no process.
cat > "$WORK/pickers.json" << EOF
[
  {"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[-10,-10],"length":20,"width":20,"height":20,"operation":"new_body"}},
  {"cmd":"create_print_profile","kind":"printer","name":"Bench","values":{"nozzle_diameter":0.4}}
]
EOF
"$CLI" run "$WORK/pickers.json" --save "$WORK/pickers.mitcad" > "$WORK/cli-pickers.log" 2>&1 ||
  { cat "$WORK/cli-pickers.log"; ui_fail "mitcad-cli (pickers)"; }
# My library in the test's own folder: a process for Bench and one for
# another printer, by their names' @.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
mkdir -p "$MITCAD_PRINT_LIBRARY_DIR/print/processes"
for process in "fine-bench:Fine @Bench:0.12" "coarse-alpha:Coarse @Alpha:0.28"; do
  IFS=: read -r id name layer <<< "$process"
  printf '{"format": "mitcad-print-item", "version": 1, "profile": {"id": "%s", "name": "%s", "kind": "process", "values": {"layer_height": %s}, "version": 1}}\n' \
    "$id" "$name" "$layer" > "$MITCAD_PRINT_LIBRARY_DIR/print/processes/$id.json"
done
# The card's Material picker (mitcad#1411): a box in a project whose
# library has the material Project PETG; My library gets Shop TPU before
# that part starts (material_item writes an item file as Save to does).
PROJECT=$WORK/project
mkdir -p "$PROJECT/.mitcad" "$PROJECT/print-library/materials"
printf '{"format": "mitcad-project", "version": 1}\n' > "$PROJECT/.mitcad/project.json"
material_item() {
  printf '{"format": "mitcad-print-item", "version": 1, "material": {"id": "%s", "name": "%s", "density": 1.25, "filament": {"filament_type": "%s", "temperature": 230}, "version": 1}}\n' \
    "$2" "$3" "$4" > "$1/$2.json"
}
material_item "$PROJECT/print-library/materials" project_petg "Project PETG" PETG
cat > "$WORK/material.json" << EOF
[
  {"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[-10,-10],"length":20,"width":20,"height":20,"operation":"new_body"}}
]
EOF
"$CLI" run "$WORK/material.json" --save "$PROJECT/material.mitcad" > "$WORK/cli-material.log" 2>&1 ||
  { cat "$WORK/cli-material.log"; ui_fail "mitcad-cli (material)"; }

# menu_line "TAB/GROUP": the entries of that group's menu as last logged.
menu_line() { grep -F "Ribbon menu $1: " "$UI_LOG" | tail -1 | sed "s|.*Ribbon menu $1: ||"; }

# section_fits NAME: the selection card's NAME section (Make, Create) as
# last logged (mitcad#1178): inside the card and what of it shows, its
# right frame whole, with the same margin on both sides unless the page
# scrolls.
section_fits() {
  local line l r cl cr vr
  line=$(grep -F "Selection card section $1: " "$UI_LOG" | tail -1)
  [ -n "$line" ] || ui_fail "no place logged for the $1 section"
  read -r l r cl cr vr <<< "$(sed -n 's/.*: \(-*[0-9]*\)\.\.\(-*[0-9]*\) of card \(-*[0-9]*\)\.\.\(-*[0-9]*\), visible to \(-*[0-9]*\).*/\1 \2 \3 \4 \5/p' <<< "$line")"
  [ -n "$vr" ] || ui_fail "the $1 section's place unread: $line"
  { [ "$l" -ge "$cl" ] && [ "$r" -le "$cr" ] && [ "$r" -le "$vr" ]; } ||
    ui_fail "the $1 section runs past the card: $line"
  if [[ $line != *", scrolled" ]]; then
    local d=$(((l - cl) - (cr - r)))
    [ "${d#-}" -le 1 ] || ui_fail "the $1 section's margins differ (left $((l - cl)), right $((cr - r))): $line"
  fi
  echo "ok   the $1 section inside the card ($l..$r of $cl..$cr, visible to $vr)"
}

# group_menu "TAB/GROUP" "entries": opens the group's menu, checks its
# entries exactly and closes it.
group_menu() {
  ui_mark
  ui_step "open the $1 menu"                ui_click_logged "Ribbon $1"
  ui_expect_new "Ribbon menu $1: " "the $1 menu opened"
  [ "$(menu_line "$1" | sed 's/…/.../g')" = "${2//…/...}" ] ||
    ui_fail "the $1 menu is '$(menu_line "$1")', not '$2'"
  echo "ok   the $1 menu: $2"
  ui_step "close it (Esc)"                  ui_key Escape
}

# annotate_entry downs: the Annotate group's entry that many down its menu.
# Chosen as a step (ui_step's sync): the command's card is laid out and
# its pick places are logged again clear of it (mitcad#1086) before the
# next step reads them; without the sync the pick read the places logged
# as the input started, one of them under the card.
annotate_entry() {
  ui_step "open the Annotate menu"          ui_click_logged "Ribbon MAKE_PRINT/ANNOTATE"
  ui_expect_new "Ribbon menu MAKE_PRINT/ANNOTATE: " "the Annotate menu opened"
  xdotool key --delay 80 --repeat "$1" Down
  ui_step "choose entry $1 (Enter)"         ui_key Return
}

ui_start_display
# Every Make button clicked in sight: without labels, which the Floating
# toolbar panel shows by default (mitcad#1990) and which fold the groups at
# the right in a narrower window.
ui_icons_only
ui_start_app --open "$WORK/make.mitcad" --no-native-dialogs --chrome=floating
ui_expect_log "Opened $WORK/make.mitcad" "the design opened"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Make markers: none" "no markers on the Solid tab"

echo "--- The tabs, and the Solid tab without the moved commands"
# The toolbar panel shows the Design workspace's tabs; Make is a workspace
# of its own, chosen from the selector (mitcad#1990, ui_click_tab).
for tab in SOLID SURFACE MESH "SHEET PARTS" ASSEMBLY BUILD MANAGE; do
  ui_expect_log "Ribbon tab $tab at" "the $tab tab"
done
for tab in MAKE_PRINT MAKE_LASER MAKE_CNC; do
  ui_expect_log "Ribbon tab $tab out of sight" "the $tab tab in the Make workspace"
done
ui_expect_log "Ribbon workspace at" "the workspace selector"
for group in "SOLID/MODIFY:Edit Materials" "SOLID/ASSEMBLE:Insert Component" "SOLID/INSPECT:Remove Section Analysis"; do
  ui_mark
  ui_step "open the ${group%%:*} menu"      ui_click_logged "Ribbon ${group%%:*}"
  ui_expect_new "Ribbon menu ${group%%:*}: " "the ${group%%:*} menu opened"
  [ -n "$(menu_line "${group%%:*}")" ] || ui_fail "no entries logged for ${group%%:*}"
  case "$(menu_line "${group%%:*}")" in
  *"${group#*:}"*) ui_fail "${group#*:} is still in ${group%%:*}: $(menu_line "${group%%:*}")" ;;
  esac
  echo "ok   ${group#*:} has left ${group%%:*}"
  ui_step "close it (Esc)"                  ui_key Escape
done
# Render Image's home is the Render workspace: the Solid tab has no Render
# group (the owner, 18.11.2026), and none named Make (mitcad#1070).
grep -F "Ribbon SOLID/RENDER at" "$UI_LOG" && ui_fail "a Render group on the Solid tab"
echo "ok   no Render group on the Solid tab"
grep -F "Ribbon SOLID/MAKE" "$UI_LOG" && ui_fail "a Make group on the Solid tab"
echo "ok   no Make group on the Solid tab"
# Surface and Sheet Parts are tabs of their own (mitcad#1975).
grep -E "Ribbon SOLID/(SURFACE|SHEET PARTS) at" "$UI_LOG" && ui_fail "a Surface or Sheet Parts group on the Solid tab"
echo "ok   no Surface or Sheet Parts group on the Solid tab"
# The Assemble group on the Solid tab as well as the Assembly tab's
# (mitcad#2690, on Solid again since mitcad#2859).
ui_expect_log "Ribbon SOLID/ASSEMBLE at" "the Assemble group on the Solid tab"

echo "--- The Make workspace's tabs and their groups"
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown"
ui_expect_new "Ribbon workspace: MAKE (tabs MAKE_PRINT, MAKE_LASER, MAKE_CNC)" "the Make workspace's three tabs"
for group in SLICE PRINTERS PREPARE MATERIALS ANNOTATE INSPECT; do
  ui_expect_new "Ribbon MAKE_PRINT/$group at" "its $group group"
done
ui_expect_new "Browser Make markers: Root/Bodies/Body2: Own print settings: Walls" \
  "the Browser marks Body2, which sets Walls of its own"
grep -F "Browser Make markers: " "$UI_LOG" | tail -1 | grep -qF "Body1" && ui_fail "Body1 marked"
echo "ok   Body1 not marked"
annotate="Dimension | Add Annotation… | Datum Label | Feature Control Frame | Hole Callout | Material Note | Process Note | - | Annotations…"
inspect="Measure | Interference | Section Analysis | Physical Properties | Center of Mass | Add Comment"
# Groups of one command: a plain caption, no menu (mitcad#5947).
ui_expect_log "Ribbon group MAKE_PRINT/SLICE caption plain: one command" "the Slice caption plain"
group_menu "MAKE_PRINT/PRINTERS" "Printers… | Processes… | Plates…"
group_menu "MAKE_PRINT/PREPARE" "Print Analysis | Split for Print Bed | Print Regions | Support Regions | Print Appearance"
ui_expect_log "Ribbon group MAKE_PRINT/MATERIALS caption plain: one command" "the Materials caption plain"
group_menu "MAKE_PRINT/ANNOTATE" "$annotate"
group_menu "MAKE_PRINT/INSPECT" "$inspect"
# Every command of 3D Print's own groups a button of its own (the owner,
# 18.11.2026).
for id in make.printers make.processes make.plates inspect.print_analysis make.split_for_bed make.print_regions make.support_regions make.print_appearance make.print3d; do
  ui_expect_log "Ribbon button $id at" "$id a button on the 3D Print tab"
done
ui_mark
ui_step "the Laser tab"                    ui_click_tab "MAKE_LASER"
ui_expect_new "Ribbon tab shown: MAKE_LASER" "the Laser tab shown"
for group in NEST EXPORT MATERIALS ANNOTATE INSPECT; do
  ui_expect_new "Ribbon MAKE_LASER/$group at" "its $group group"
done
group_menu "MAKE_LASER/EXPORT" "Export Flat Pattern… | Export Bend Table… | Export Face as DXF…"
group_menu "MAKE_LASER/ANNOTATE" "$annotate"
ui_mark
ui_step "the CNC tab"                      ui_click_tab "MAKE_CNC"
ui_expect_new "Ribbon tab shown: MAKE_CNC" "the CNC tab shown"
for group in SETUP "2D MILLING" "3D MILLING" TURNING TOOLPATH MATERIALS ANNOTATE INSPECT; do
  ui_expect_new "Ribbon MAKE_CNC/$group at" "its $group group"
done
group_menu "MAKE_CNC/SETUP" "New Setup | New Pattern | Machines and Tools… | Tool Library… | Nest Parts… | Export Nest PDF… | - | Send to JLCCNC…"
group_menu "MAKE_CNC/2D MILLING" "Facing | Contour | Trace | 2D Chamfer | V-Carve | Pocket | Adaptive Clearing | Rest Machining | Drill | Helical Bore | Thread Milling | Router Edge Milling"
group_menu "MAKE_CNC/3D MILLING" "3D Adaptive Clearing | 3D Roughing | Raster Finishing | Waterline Finishing | Horizontal Finishing | Round Finishing | Deburr"
group_menu "MAKE_CNC/TURNING" "Turn Facing | Turn Roughing | Turn Finishing | Turn Drill | Grooving | Parting Off | Threading | Points Profile"
group_menu "MAKE_CNC/TOOLPATH" "Generate | Simulate | Post Process…"
group_menu "MAKE_CNC/INSPECT" "$inspect"

echo "--- The moved commands from their new places"
# Manage is Design's: that workspace chosen first.
ui_step "the Design workspace"             ui_workspace DESIGN
ui_mark
ui_step "the Manage tab"                   ui_click_tab "MANAGE"
ui_expect_new "Ribbon tab shown: MANAGE" "the Manage tab shown"
group_menu "MANAGE/MATERIALS" "Edit Materials… | Edit Appearances…"
ui_mark
ui_step "open the Manage Materials menu"   ui_click_logged "Ribbon MANAGE/MATERIALS"
ui_expect_new "Ribbon menu MANAGE/MATERIALS: " "the Materials menu opened"
xdotool key --delay 80 --repeat 1 Down
ui_step "Edit Materials… (Enter)"          ui_key Return
ui_expect_new "Materials opened" "the Materials window from the Manage tab's Materials group"
ui_focus_dialog '^Materials$'
ui_step "close it (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown again"
ui_mark
ui_step "Printers…"                        ui_click_logged "Ribbon button make.printers"
ui_expect_new "Printers opened" "the Printers manager from the 3D Print group (mitcad#1135)"
ui_focus_dialog '^Printers$'
ui_step "close it (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "Processes…"                       ui_click_logged "Ribbon button make.processes"
ui_expect_new "Processes opened" "the Processes manager from the 3D Print group"
ui_focus_dialog '^Processes$'
ui_step "close it (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "Print Analysis"                   ui_click_logged "Ribbon button inspect.print_analysis"
ui_expect_new "Command Print Analysis started" "Print Analysis from the 3D Print group"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Print Analysis cancelled" "cancelled"
ui_mark
ui_step "Send to Slicer"                   ui_click_logged "Ribbon button make.print3d"
ui_expect_new "Command Send to Slicer started" "Send to Slicer (once 3D Print) from the 3D Print group"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "cancelled"
ui_mark
ui_step "the Laser tab"                    ui_click_tab "MAKE_LASER"
ui_expect_new "Ribbon tab shown: MAKE_LASER" "the Laser tab shown again"
ui_mark
ui_step "Export Flat Pattern…"             ui_click_logged "Ribbon button sheet.export_dxf"
ui_type_path "Export Flat Pattern" "$WORK/flat.dxf"
ui_focus_main
# The design's file name with the body's (mitcad#5484): the extrude after
# SheetRules1 is a sheet-metal body too (Body2), so the design has two.
ui_expect_new "Export Flat Pattern suggests make - Body1.dxf" "the design's and the body's name suggested"
ui_expect_new "Exported $WORK/flat.dxf: dxf flat pattern of Body1" "the flat pattern written from the Laser tab" 30
[ -s "$WORK/flat.dxf" ] || ui_fail "no flat pattern DXF"

echo "--- Export Face as DXF… (Laser and the face's context menu)"
# The faces' pick places are logged while a command's input takes faces:
# Dimension started and cancelled.
ui_mark
ui_step "Dimension"                        ui_click_logged "Ribbon button make.dimension"
ui_expect_new "Pick face F5.b0/F5:end(r{c1" "the top face's pick place"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Dimension cancelled" "cancelled"
ui_mark
ui_step "right-click the top face"         xdotool mousemove $(ui_pick_at "face F5.b0/F5:end(r{c1") click 3
ui_expect_new "Context menu: " "its context menu"
grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/…/.../g' | grep -qF "Export Face as DXF..." ||
  ui_fail "no Export Face as DXF… in the face's context menu"
ui_step "Export Face as DXF…"              ui_menu_choose "Export Face as DXF…"
# A planar face: the panel opens with it in Face, Outline at Body along the
# face (mitcad#5281).
ui_expect_new "Export Face as DXF: a planar face selected, the panel opens with it" "the panel from the context menu"
ui_expect_new "Command Export Face as DXF... started" "the panel opened with the face"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/face2.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/face2.dxf: dxf outline of Body2 along F5:end(" "written from the context menu" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed"
ui_expect_log "Selected: 1 face" "the top face selected by the right click"
# The face selected again: the Laser tab's button.
ui_step "clear the selection (Esc)"        ui_key Escape
ui_mark
ui_step "select the top face"              ui_click_pick "face F5.b0/F5:end(r{c1"
ui_expect_new "Selected: 1 face" "the top face selected"
ui_mark
ui_step "Export Face as DXF…"              ui_click_logged "Ribbon button make.export_face_dxf"
ui_expect_new "Export Face as DXF: a planar face selected, the panel opens with it" "the panel from the Laser tab"
ui_expect_new "Command Export Face as DXF... started" "the panel opened with the face again"
ui_step "Export (Enter)"                   ui_key Return
ui_type_path "Export Face as DXF" "$WORK/face.dxf"
ui_focus_main
ui_expect_new "Exported $WORK/face.dxf: dxf outline of Body2 along F5:end(" "written from the Laser tab" 30
ui_expect_new "Done Export Face as DXF..." "the panel closed again"
[ -s "$WORK/face.dxf" ] || ui_fail "no face DXF"
ui_step "clear the selection (Esc)"        ui_key Escape

echo "--- The Annotate group places each kind"
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown for Annotate"
ui_mark
ui_step "Dimension"                        ui_click_logged "Ribbon button make.dimension"
ui_expect_new "Command Dimension started" "Dimension started"
ui_step "pick the counterbore"             ui_click_pick "face F5.b0/F6:hole0.cbore_wall"
ui_expect_new "Dimension Selection 1: 1 face" "the round face picked"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: Diameter1" "kept as the counterbore's diameter"
ui_expect_new "Done Dimension" "the panel closed"

ui_mark
ui_step "Add Annotation…"                  ui_click_logged "Ribbon button make.note"
ui_expect_new "Command Add Annotation… started" "Add Annotation… started"
ui_step "pick the top face"                ui_click_pick "face F5.b0/F5:end(r{c1"
ui_expect_new "Add Annotation… Pick: 1 face" "the top face picked"
# The text still blank (mitcad#2796): the panel asks for it as a hint, not
# as a failure, and previews no note; Add (Ctrl+Enter in its Text box, a
# box of several lines since mitcad#6044, where Enter starts a new line)
# is refused, the panel and its pick stay, and no note is added.
note_text_asked() { # $1: what was done
  ui_expect_new "Preview Add Annotation…: not built: Type the note's text." "$1: the text asked for"
  ui_sync
  grep -qF "Panel Add Annotation… error: " < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "$1: a failure shown for the blank text"
  grep -qF -e "Annotation preview: Note" -e "Annotation preview drawn: Note" \
    < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "$1: a note previewed without text"
  echo "ok   $1: no failure, no note previewed"
}
note_add_refused() { # $1: what the text is
  ui_mark
  ui_step "add (Ctrl+Enter in the Text box) with $1" \
    eval 'ui_click_logged "Panel Add Annotation… input text"; ui_sync; ui_key ctrl+Return'
  ui_expect_new "Panel Add Annotation…: Ctrl+Enter in a text box is OK" "Ctrl+Enter asks for Add with $1"
  ui_expect_new "Add Annotation…: OK refused" "Add refused with $1"
  note_text_asked "Ctrl+Enter with $1"
  grep -qF -e "Annotation kept: " -e "Done Add Annotation…" -e "Command Add Annotation… cancelled" \
    < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "Ctrl+Enter with $1 added a note or closed the panel"
  echo "ok   the panel open, nothing added with $1"
}
note_text_asked "the pick with the text blank"
note_add_refused "the text blank"
ui_mark
ui_type_in "Panel Add Annotation… input text" "   "
note_text_asked "only spaces typed"
note_add_refused "only spaces"
# Text typed: the note is previewed on the pick kept; cleared back to
# blank, its preview goes without a failure.
ui_mark
ui_type_in "Panel Add Annotation… input text" "Deburr"
ui_expect_new "Annotation preview drawn: Note1 = Deburr" "the note previewed on the pick kept"
ui_mark
ui_step "clear the text"                   eval 'ui_click_logged "Panel Add Annotation… input text"; ui_sync; ui_key ctrl+a BackSpace'
ui_expect_new "Annotation preview drawn: none" "the preview gone with the text"
note_text_asked "the text cleared"
ui_mark
ui_type_in "Panel Add Annotation… input text" "Deburr"
# Its preview before Add (mitcad#1097): the note the model places in the
# view, drawn dimmed; added, the note is where its preview was.
ui_expect_new "Annotation preview: Note1 note" "the note previewed before Add"
ui_expect_new "Annotation preview drawn: Note1 = Deburr" "the preview drawn with its text"
read -r px py <<< "$(ui_logged_at "Annotation preview label Note1")"
ui_mark
ui_step "add (Ctrl+Enter)"                 ui_key ctrl+Return
ui_expect_new "Annotation kept: Note1" "the note added"
ui_expect_new "Annotation preview drawn: none" "the preview gone with the panel"
read -r nx ny <<< "$(ui_logged_at "Annotation label Note1")"
[ "$px,$py" = "$nx,$ny" ] || ui_fail "Note1's text at $nx,$ny, its preview's at $px,$py"
echo "ok   the note added where its preview was ($nx,$ny)"

ui_mark
annotate_entry 3
ui_expect_new "Command Datum Label started" "Datum Label from the Annotate menu"
ui_step "pick the top face"                ui_click_pick "face F5.b0/F5:end(r{c1"
ui_expect_new "Datum Label Pick: 1 face" "the top face picked"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: DatumA" "the datum label, its first free letter"

ui_mark
annotate_entry 4
ui_expect_new "Command Feature Control Frame started" "Feature Control Frame from the Annotate menu"
ui_step "pick the top face"                ui_click_pick "face F5.b0/F5:end(r{c1"
ui_expect_new "Feature Control Frame Pick: 1 face" "the top face picked"
ui_expect_new "Panel Feature Control Frame action tolerance.0 at" "Tolerance… placed"
ui_step "Tolerance…"                       ui_click_logged "Panel Feature Control Frame action tolerance.0"
ui_expect_new "Feature Control Frame dialog opened: " "the frame's dialog"
ui_focus_dialog '^Feature Control Frame$'
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Feature Control Frame tolerance chosen: " "its tolerance chosen"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: Frame1" "the frame added"

ui_mark
annotate_entry 5
ui_expect_new "Command Hole Callout started" "Hole Callout from the Annotate menu"
ui_step "pick the counterbore"             ui_click_pick "face F5.b0/F6:hole0.cbore_wall"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: HoleCallout1" "the hole callout added"
ui_expect_new "HoleCallout1 = Ø6.6 THRU / ⌴ Ø11 ↧ 4" "written from the hole"

ui_mark
annotate_entry 6
ui_expect_new "Command Material Note started" "Material Note from the Annotate menu"
ui_step "pick the top face"                ui_click_pick "face F5.b0/F5:end(r{c1"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: Material1" "the material note added"

ui_mark
annotate_entry 7
ui_expect_new "Command Process Note started" "Process Note from the Annotate menu"
ui_step "pick the top face"                ui_click_pick "face F5.b0/F5:end(r{c1"
ui_step "add (Enter)"                      ui_key Return
ui_expect_new "Annotation kept: ProcessNote1" "the process note added"
ui_expect_new "ProcessNote1 = Printer: Bench / Process: Standard / Walls: 5" \
  "written from the body's print settings"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Measure measures"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "Measure started"
ui_expect_new "Measure history at" "its panel laid out"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Measure Keep as Dimension" &&
  ui_fail "the Measure panel still has Keep as Dimension"
echo "ok   no Keep as Dimension in the Measure panel"
ui_step "close (Enter)"                    ui_key Return
ui_expect_new "Closed Measure" "Measure closed"

echo "--- The selected body's card"
ui_mark
ui_step "select Body2 in the Browser"      ui_click_logged "Browser Root/Bodies/Body2"
ui_expect_new "printer Bench (component Root); process Standard (component Root); own: Walls = 5 (body Body2)" \
  "the card: the printer, the process and Walls set on the body"
ui_expect_new "Make card: Body2: material " "with its material"
ui_expect_new "Make card value perimeters at" "Walls' field placed"
ui_mark
ui_step "Walls' field"                     ui_click_logged "Make card value perimeters"
ui_key ctrl+a
xdotool type --delay 40 "3"
ui_step "confirm (Enter)"                  ui_key Return
ui_expect_new "Make card Walls set: 3" "Walls set on the body"
ui_expect_new "own: Walls = 3 (body Body2)" "the card shows 3"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "own: Walls = 5 (body Body2)" "one undo step: 5 again"
ui_expect_new "Selection card section Make: " "the Make section's place logged"
section_fits Make

echo "--- Add Print Value… and the remove button (mitcad#1178)"
ui_mark
ui_step "select Body1 in the Browser"      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Make card: Body1: " "Body1's card"
ui_expect_new "process Standard (component Root); own: none" "no print values of its own"
ui_expect_new "Make card add value at" "Add Print Value… placed"
# The row is logged only when it changes, from "none" at start: no line
# yet means none.
create="$(grep -F 'Selection card create: ' "$UI_LOG" | tail -1)"
[ -z "$create" ] || [ "$create" = "Selection card create: none" ] ||
  ui_fail "a Create row on the Make tab: $create"
echo "ok   no Create row on the Make tab"
ui_mark
ui_step "Add Print Value…"                 ui_click_logged "Make card add value"
ui_expect_new "Add print value opened for Body1: " "the picker opened"
ui_focus_dialog '^Add Print Value$'
xdotool type --delay 40 "Walls"
ui_expect_new "Add print value search: Walls: " "Walls searched"
grep -F "Add print value search: " "$UI_LOG" | tail -1 | grep -qF ", current perimeters" ||
  ui_fail "Walls is not the current setting: $(grep -F 'Add print value search: ' "$UI_LOG" | tail -1)"
echo "ok   Walls first"
ui_step "add (Enter)"                      ui_key Return
ui_focus_main
ui_expect_new "Add print value chose perimeters" "Walls chosen"
ui_expect_new "Make card Walls added: 2" "added to Body1 at the process's 2"
ui_expect_new "process Standard (component Root); own: Walls = 2 (body Body1)" "its row on the body"
ui_expect_new "Make card value perimeters icon body" "with the body's icon"
ui_expect_new "Make card value perimeters focused" "its field focused"
ui_expect_new "Make card remove perimeters at" "its remove button"
ui_expect_new "Root/Bodies/Body1: Own print settings: Walls" "the Browser marks Body1"
ui_mark
ui_step "Walls' field"                     ui_click_logged "Make card value perimeters"
ui_key ctrl+a
xdotool type --delay 40 "4"
ui_step "confirm (Enter)"                  ui_key Return
ui_expect_new "Make card Walls set: 4" "4 typed is set on the body"
ui_expect_new "own: Walls = 4 (body Body1)" "the card shows 4"
ui_expect_new "Selection card section Make: " "the Make section's place logged"
section_fits Make
ui_mark
ui_step "remove Walls"                     ui_click_logged "Make card remove perimeters"
ui_expect_new "Make card Walls removed" "the remove button clears it on the body"
ui_expect_new "process Standard (component Root); own: none" "no row: the process's Walls again"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "own: Walls = 4 (body Body1)" "one undo step: 4 again"
ui_mark
ui_step "the Solid tab"                    ui_click_tab "SOLID"
ui_expect_new "Ribbon tab shown: SOLID" "the Solid tab shown"
ui_expect_new "Make card: none" "no card on the Solid tab"
ui_expect_new "Browser Make markers: none" "no markers on the Solid tab"

echo "--- The card's Printer and Process pickers (mitcad#1239)"
# printer_choose: the card's Printer picker opened, "Bench" typed, Enter.
printer_choose() {
  ui_mark
  ui_step "open the Printer picker"        ui_click_logged "Make card printer"
  ui_expect_new "Printer picker opened: " "the card's Printer picker opened"
  ui_focus_dialog '^Printer Picker$'
  ui_mark
  xdotool type --delay 40 -- "Bench"
  ui_expect_new "Printer picker search: Bench, first Bench" "Bench found"
  ui_mark
  ui_step "choose (Enter)"                 ui_key Return
  ui_expect_new "Printer picker chose: Bench" "Bench chosen"
  ui_focus_main
  ui_expect_new "Make card Printer set: Bench" "set as the design's printer"
  ui_expect_new "printer Bench (component Root); process Slicer default (default)" \
    "the card shows it at once, chosen on the root"
}
ui_stop_app
ui_start_app --open "$WORK/pickers.mitcad" --no-native-dialogs --chrome=floating
ui_expect_log "Opened $WORK/pickers.mitcad" "the design without a printer opened"
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown"
ui_mark
ui_step "select Body1 in the Browser"      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Make card: Body1: material " "Body1's card"
ui_expect_new "printer Slicer default (default); process Slicer default (default)" "no printer and no process chosen"
ui_expect_new "Make card rows: Printer, Process, Material" "the rows from the widest choice: Printer, Process, Material"
printers=$(grep -F "Make card printers: " "$UI_LOG" | tail -1)
case "$printers" in
  *Bench*) echo "ok   the Printer picker lists the printers: ${printers#*: }" ;;
  *) ui_fail "the Printer picker lists '${printers#*: }'" ;;
esac
ui_expect_new "Make card processes: Alpha: Coarse @Alpha | Bench: Fine @Bench" \
  "the library's processes under their printers"
printer_choose
ui_expect_new "Make card processes: Bench: Fine @Bench | Alpha: Coarse @Alpha" \
  "the design's printer's processes first now (mitcad#1216)"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "printer Slicer default (default); process Slicer default (default)" \
  "one undo step: Slicer default again"
printer_choose
ui_mark
ui_step "open the Process picker"          ui_click_logged "Make card process"
ui_expect_new "Process picker opened: " "the card's Process picker opened"
ui_expect_new "Process picker sections: Bench 1 | Alpha 1" "Bench's library process first"
ui_focus_dialog '^Process Picker$'
ui_mark
xdotool type --delay 40 -- "@Bench"
ui_expect_new "Process picker search: @Bench, first " "the process for Bench found"
ui_mark
ui_step "choose (Enter)"                   ui_key Return
ui_expect_new "Process picker chose: " "chosen"
ui_focus_main
ui_expect_new "Make card Process set: Fine @Bench" "the library's process chosen"
ui_expect_new "printer Bench (component Root); process Fine @Bench (body Body1)" \
  "copied into the design and set on the body"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "printer Bench (component Root); process Slicer default (default)" \
  "one undo step: the body without a process again"
ui_mark
ui_step "open the Printer picker"          ui_click_logged "Make card printer"
ui_expect_new "Printer picker opened: " "the card's Printer picker opened"
ui_focus_dialog '^Printer Picker$'
ui_mark
xdotool type --delay 40 -- "Printers"
ui_expect_new "Printer picker search: Printers, first Printers…" "the last row found"
ui_mark
ui_step "choose (Enter)"                   ui_key Return
ui_expect_new "Make card printer manager: design/bench" "Printers… on the design's printer"
ui_expect_new "Printers opened" "the Printers manager opened"
ui_expect_new "Profile selected: printer Bench (design)" "on Bench"
ui_focus_dialog '^Printers$'
ui_step "close it (Esc)"                   ui_key Escape
ui_focus_main
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Make card Printer set: "; then
  ui_fail "Printers… changed the printer"
fi
echo "ok   Printers… keeps the printer"

echo "--- The card's Material picker (mitcad#1411)"
mkdir -p "$MITCAD_PRINT_LIBRARY_DIR/materials"
material_item "$MITCAD_PRINT_LIBRARY_DIR/materials" shop_tpu "Shop TPU" TPU
ui_stop_app
ui_start_app --open "$PROJECT/material.mitcad" --no-native-dialogs --chrome=floating
ui_expect_log "Opened $PROJECT/material.mitcad" "the box in the project opened"
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon tab shown: MAKE_PRINT" "the 3D Print tab shown"
ui_mark
ui_step "select Body1 in the Browser"      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Make card: Body1: material Steel (default)" "Body1 of the design's default"
ui_expect_new "Make card material at" "the Material row's place"
ui_mark
ui_step "open the Material picker"         ui_click_logged "Make card material"
ui_expect_new "Material picker opened: " "the card's Material picker opened"
ui_expect_new "current Default (Steel)" "on the design's default"
ui_expect_new "Material picker sections: This project 1 | My library 1 | Built-in " \
  "the project's and My library's materials under their headings, the built-in ones after them"
ui_focus_dialog '^Material Picker$'
ui_mark
xdotool type --delay 40 -- "Shop TPU"
ui_expect_new "Material picker search: Shop TPU, first Shop TPU" "My library's Shop TPU found"
ui_mark
ui_step "choose (Enter)"                   ui_key Return
ui_expect_new "Material picker chose: Shop TPU" "Shop TPU chosen"
ui_focus_main
ui_expect_new "Make card material of Body1: shop_tpu" "given to Body1"
ui_expect_new "Material shop_tpu set for 1 body(ies), appearance " "as Send to Slicer's material rows give it"
ui_expect_new "Make card: Body1: material Shop TPU (body)" "the card shows it, set on the body"
ui_mark
ui_step "open the Material picker"         ui_click_logged "Make card material"
ui_expect_new "Material picker opened: " "opened again"
ui_expect_new "current Shop TPU" "on Shop TPU now"
ui_expect_new "Material picker sections: This design 1 | This project 1 | Built-in " \
  "Shop TPU copied into the design: under This design, My library has no other"
ui_focus_dialog '^Material Picker$'
ui_step "close it (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Set Material of Body1" "one undo step"
ui_expect_new "Make card: Body1: material Steel (default)" "the design's default again"
ui_mark
ui_step "open the Material picker"         ui_click_logged "Make card material"
ui_expect_new "Material picker sections: This project 1 | My library 1 | Built-in " \
  "the copy gone with the same step: Shop TPU in My library again"
ui_focus_dialog '^Material Picker$'
ui_mark
xdotool type --delay 40 -- "Edit materials"
ui_expect_new "Material picker search: Edit materials, first Edit materials…" "its last row, Edit materials…"
ui_mark
ui_step "Edit materials… (Enter)"          ui_key Return
ui_expect_new "Make card Edit materials… of Steel (Body1)" "for the body's material"
ui_expect_new "Materials opened for bodies F1.b0" "the Materials window opened for Body1"
ui_focus_dialog '^Materials$'
ui_step "close"                            ui_click_logged "Materials close"
ui_focus_main
ui_sync
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Make card material of "; then
  ui_fail "Edit materials… changed the material"
fi
echo "ok   Edit materials… keeps the material"

echo "--- Docked: the Make workspace's tabs and their groups"
ui_stop_app
ui_start_app --open "$WORK/make.mitcad" --no-native-dialogs --chrome=docked
# The Docked tab row's selector (mitcad#2082): Design's tabs at first,
# Make's out of sight until Make is chosen (ui_click_tab chooses it).
ui_expect_log "Ribbon workspace at" "the workspace selector in the Docked layout"
ui_expect_log "Ribbon tab MANAGE at" "the MANAGE tab in the Docked layout"
for tab in MAKE_PRINT MAKE_LASER MAKE_CNC; do
  ui_expect_log "Ribbon tab $tab out of sight" "the $tab tab in the Make workspace, Docked"
done
ui_mark
ui_step "the 3D Print tab"                 ui_click_tab "MAKE_PRINT"
ui_expect_new "Ribbon workspace: MAKE (tabs MAKE_PRINT, MAKE_LASER, MAKE_CNC)" "the Make workspace's three tabs, Docked"
for group in SLICE PRINTERS PREPARE MATERIALS ANNOTATE INSPECT; do
  ui_expect_new "Ribbon MAKE_PRINT/$group at" "its $group group, Docked"
done
ui_mark
ui_step "Dimension (Docked)"               ui_click_logged "Ribbon button make.dimension"
ui_expect_new "Command Dimension started" "Dimension started from the Docked toolbar"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Dimension cancelled" "cancelled"

ui_finish "the Make workspace's tabs"
