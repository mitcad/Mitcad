#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/Command.hpp
# check-all sources: app/commands/ModifyCommands.cpp app/commands/SheetCommands.cpp app/MainWindowSheet.cpp
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/ConstructCommands.cpp
# check-all sources: app/commands/JointCommands.cpp app/commands/PrimitiveCommands.cpp
# check-all sources: app/commands/FilletCommands.cpp app/commands/FaceCommands.cpp app/commands/MoveCommands.cpp
# check-all sources: app/commands/MaterialCommands.cpp app/commands/DogboneCommands.cpp
# check-all sources: app/commands/MortiseTenonCommands.cpp app/commands/ConvertMeshCommands.cpp
# check-all sources: app/MainWindow.cpp app/files/MainWindowFiles.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/web/MainWindowWeb.cpp
# check-all sources: app/resources/layout/default.json app/framework/CommandLayout.cpp app/commands/InspectCommands.cpp
# The modelling tabs' menus in their sections (mitcad#1778, mitcad#1975),
# through the real UI, in the Floating layout (in the Docked one in the
# test's Docked run, ui-solid-menus-docked): SOLID's
# MODIFY, ASSEMBLE (again since mitcad#2859), CONSTRUCT, INSPECT and INSERT,
# SURFACE's CREATE, MODIFY and CONSTRUCT, SHEET PARTS's CREATE, MODIFY,
# RULES and CONSTRUCT (mitcad#3955), MESH's INSERT, REPAIR, MODIFY, CONVERT and
# CONSTRUCT (mitcad#5250), ASSEMBLY's ASSEMBLE (mitcad#2690),
# INSPECT (mitcad#7585) and INSERT (mitcad#2859) and MANAGE's MATERIALS, LIBRARIES, SHARE,
# RULES and DESIGN as they open, every entry in its
# place and a separator between two sections (app/COMMANDS.md,
# "Sections"), so that a command registered out of its section's place
# fails here; and each group's own buttons in the menu's order, as the
# ribbon logs them when it makes the group ("Ribbon group SOLID/MODIFY
# buttons: ..."). Surface and Sheet Parts show SOLID's CONSTRUCT group too
# (a second place, mitcad#1975).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-solid-menus-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
# The whole layout: MitCad Cloud's entries too, available whatever this
# computer's preference says (mitcad#2988).
export MITCAD_CLOUD_AVAILABLE=1

MODIFY="Press Pull | Fillet | Chamfer | Router Edge | Shell | Knurl | Draft"
MODIFY="$MODIFY | - | Offset Face | Move Face | Replace Face | Fill Cavity | Split Face | Delete Face"
# The edits of a body's faces by themselves (mitcad#7919).
MODIFY="$MODIFY | Synchronous Modeling > [Linear Dimension | Radial Dimension | Fillet Radius | Move Face | Offset Face | Replace Face | Offset Surface | Delete Face]"
MODIFY="$MODIFY | - | Combine | Split Body | Panelize | Scale | Wrap Body"
# The Mesh menu: second places of the Mesh tab's tools, Convert Mesh first
# (mitcad#5250).
MODIFY="$MODIFY | Mesh > [Convert Mesh | Mesh Section | Repair Mesh | Decimate Mesh | Remove Region | Segment Mesh | Fit Surface"
MODIFY="$MODIFY | Smooth Mesh | Combine Meshes | Offset Mesh | Align Mesh | Plane Cut]"
MODIFY="$MODIFY | - | Move/Copy | Clone Body | Align"
MODIFY="$MODIFY | - | Kerf Cuts | Bend Board | Flatten Board | Bend Again | Living Hinge | Joinery > [Dogbone | Mortise and Tenon]"
MODIFY="$MODIFY | - | Material | Appearance"
ASSEMBLE="New Component | Replace Component…"
ASSEMBLE="$ASSEMBLE | - | Joint | As-Built Joint | Joint Origin | Rigid Group | Constraint | Constraint Set | Pocket Insert"
# Pose Component (mitcad#3494), then Capture Position and Show Position
# (mitcad#3395) end the motion section.
ASSEMBLE="$ASSEMBLE | - | Drive Joint | Motion Link | Contact Set | Pose Component | Capture Position | Show Position"
ASSEMBLE="$ASSEMBLE | - | Let It Hang | - | Animate Joint | Explode… | - | Mode"
# The Assembly tab's Assemble group laid out wide (mitcad#2859), then its
# Insert group of the commands that put components in.
ASSEMBLY_BUTTONS="solid.new_component, assemble.joint, assemble.as_built_joint, assemble.joint_origin"
ASSEMBLY_BUTTONS="$ASSEMBLY_BUTTONS, assemble.rigid_group, assemble.constraint_one, assemble.drive_joint"
ASSEMBLY_BUTTONS="$ASSEMBLY_BUTTONS, assemble.animate_joint, assemble.explode, assemble.mode"
# Its Inspect group (mitcad#7585): Motion Study at home there, also in Solid's
# after Interference.
ASSEMBLY_INSPECT="Measure | Interference | Motion Study… | Minimum Distance | Tolerance Stack | Manufacturing Check"
ASSEMBLY_INSPECT="$ASSEMBLY_INSPECT | - | Section Analysis | - | Physical Properties | Center of Mass | - | Add To-do"
ASSEMBLY_INSERT="Insert from Library | Insert Component | Place Component | - | From an Open Design…"
ASSEMBLY_INSERT="$ASSEMBLY_INSERT | Component from Web… | - | Components in This Design…"
CONSTRUCT="Offset Plane | Plane at Angle | Tangent Plane | Midplane | Plane Through Two Edges"
CONSTRUCT="$CONSTRUCT | Plane Through Three Points | Plane Tangent to Face at Point | Plane Perpendicular to Face at Point | Plane Along Path"
# Coordinate System with the planes (mitcad#3955): a plane through its
# Origin with its Z Axis as the normal.
CONSTRUCT="$CONSTRUCT | Plane Through Edge and Point | Plane Normal to Path at Point | Offset Plane Through Point"
CONSTRUCT="$CONSTRUCT | Coordinate System"
CONSTRUCT="$CONSTRUCT | - | Axis Through Cylinder/Cone/Torus | Axis Perpendicular at Point"
CONSTRUCT="$CONSTRUCT | Axis Through Two Planes | Axis Through Two Points | Axis Through Edge"
CONSTRUCT="$CONSTRUCT | Axis Parallel Through Point | Axis Perpendicular to Face at Point"
CONSTRUCT="$CONSTRUCT | - | Point at Vertex | Point Through Two Edges | Point Through Three Planes"
CONSTRUCT="$CONSTRUCT | Point at Center of Circle/Sphere/Torus | Point at Edge and Plane | Point Along Path"
# Points for cabling and piping (mitcad#3953).
CONSTRUCT="$CONSTRUCT | Point Offset from Plane or Face | Points from Coordinates"
# A point at a solid body's center of mass (mitcad#4148).
CONSTRUCT="$CONSTRUCT | Point at Body Center of Mass"
# The Surface tab's CONSTRUCT group ends with the construction sets (mitcad#2514).
SURFACE_CONSTRUCT="$CONSTRUCT | - | New Construction Set | Deactivate Construction Set"
INSPECT="Measure | Interference | Motion Study… | Tolerance Stack | Manufacturing Check | Section Analysis | Print Analysis | Draft Analysis | Symmetry Check | Point Cloud Deviation | Minimum Radius | Continuity Analysis | Minimum Distance | Accessibility Analysis | Thickness Analysis | Zebra | Curvature Map | Isocurve Analysis | Environment Map | Surface Type Analysis | Curvature Comb | Check Geometry | Wing Parameter | Physical Properties | Center of Mass | Add To-do"
# Insert in five sections, Insert from Library its one button (mitcad#4193).
INSERT="Insert from Library | Insert Component | From an Open Design… | Component from Web… | Insert Board…"
INSERT="$INSERT | - | Import… | Insert Mesh | - | Insert DXF | Insert SVG | Insert Points"
INSERT="$INSERT | - | Image Reference | Point Cloud | - | Decal"
SURFACE_CREATE="Create Sketch | - | Surface Extrude | Surface Revolve | Surface Sweep | Surface Loft | Surface Helix"
SURFACE_CREATE="$SURFACE_CREATE | - | Patch | Ruled Surface | Boundary Surface | Blend Surface | - | Offset Surface | Midsurface"
# Reference Geometry (mitcad#3360, formerly Reference Faces) and Reference
# Edges (mitcad#3200).
SURFACE_CREATE="$SURFACE_CREATE | - | Reference Geometry | Reference Edges"
SURFACE_MODIFY="Trim | Untrim | Extend | - | Stitch | Unstitch | Flatten | Reverse Normal | - | Match Surface | Fair Surface | Rebuild Surface"
SURFACE_MODIFY="$SURFACE_MODIFY | - | Thicken | Boundary Fill"
SHEET_CREATE="Create Sketch | - | Face | Flange | Contour Flange | Hem | Convert to Sheet Metal | Insert Sheet Parts… | Lofted Flange | Contour Roll | Swept Flange | - | Bend | Fold | Jog | Bump Bending"
SHEET_MODIFY="Sheet Cut | Perforate | Bead | Extend | Punch"
SHEET_MODIFY="$SHEET_MODIFY | - | Corner Relief | Corner Round | Corner Chamfer | Corner Seam | Rip"
SHEET_MODIFY="$SHEET_MODIFY | - | Unfold | Refold | Flat Pattern | Show Flat Pattern | Bend Order"
SHEET_MODIFY="$SHEET_MODIFY | - | Export Flat Pattern… | Create Drawing of Flat Pattern… | Export Bend Table… | Send to JLCCNC Sheet Metal…"
RULES="Sheet Rules | Edit Sheet Rules"
MANAGE_RULES="$RULES | - | Plastic Rules"
DESIGN="Recompute All | Units… | Export on Save… | - | Design Properties… | Optimize Design…"
MATERIALS="Edit Materials… | Edit Appearances…"
LIBRARIES="Components in This Design… | Publish to Library… | Library Manager…"
SHARE="Publish Design to MitCad Cloud… | Web Viewer… | Update Web Viewer"
# The Mesh tab (mitcad#5250): every mesh tool a button in its group, Insert
# Mesh a second place of Solid › Insert's (its group's caption plain,
# mitcad#5947).
MESH_REPAIR="Repair Mesh | Decimate Mesh | Smooth Mesh | Remove Region"
MESH_MODIFY="Combine Meshes | Offset Mesh | Align Mesh | Plane Cut | Segment Mesh"
MESH_CONVERT="Convert Mesh | Fit Surface | Mesh Section"

# last_line "prefix": the last log line containing the prefix, without the
# prefix and what is before it.
last_line() {
  grep -F -- "$1" "$UI_LOG" | tail -1 | awk -v p="$1" '{ print substr($0, index($0, p) + length(p)) }'
}

# show_tab layout TAB: the tab shown, unless it is already (the last one
# shown since the app started).
show_tab() {
  local layout=$1 tab=$2 shown
  # SOLID at the start, before a tab was chosen.
  shown=$(last_line "Ribbon tab shown: ")
  [ "${shown:-SOLID}" = "$tab" ] && return
  ui_mark
  ui_step "the $tab tab"                   ui_click_tab "$tab"
  ui_expect_new "Ribbon tab shown: $tab" "$layout: the $tab tab shown"
}

# check_menu layout TAB/GROUP "entries": the group's menu as it opens is
# the entries ("-" a separator, "Name > [...]" a submenu), exactly.
check_menu() {
  local layout=$1 place=$2 expected=$3 menu
  show_tab "$layout" "${place%%/*}"
  ui_mark
  ui_step "open the $place menu"           ui_click_logged "Ribbon $place"
  ui_expect_new "Ribbon menu $place: " "$layout: the $place menu opened"
  ui_step "close it (Esc)"                 ui_key Escape
  menu=$(last_line "Ribbon menu $place: ")
  [ "$menu" = "$expected" ] || ui_fail "$layout: the $place menu is '$menu', not '$expected'"
  echo "ok   $layout: the $place menu in its sections"
}

# check_buttons layout TAB/GROUP "ids": the group's own buttons, in order.
check_buttons() {
  local layout=$1 place=$2 expected=$3 buttons
  ui_expect_log "Ribbon group $place buttons: " "$layout: the $place group's buttons logged"
  buttons=$(last_line "Ribbon group $place buttons: ")
  [ "$buttons" = "$expected" ] || ui_fail "$layout: the $place buttons are '$buttons', not '$expected'"
  echo "ok   $layout: the $place buttons $expected"
}

check_layout() {
  local layout=$1
  echo "=== $layout"
  check_buttons "$layout" SOLID/MODIFY "solid.press_pull, solid.fillet, solid.chamfer, solid.shell, solid.knurl"
  check_buttons "$layout" SOLID/CONSTRUCT "construct.offset_plane, construct.plane_angle, construct.midplane"
  check_buttons "$layout" SOLID/INSPECT "inspect.measure, inspect.section"
  check_buttons "$layout" SOLID/INSERT "insert.library_component"
  check_buttons "$layout" SURFACE/CREATE "sketch.create, surface.extrude, surface.patch"
  check_buttons "$layout" SURFACE/MODIFY "surface.trim, surface.thicken"
  check_buttons "$layout" SURFACE/CONSTRUCT "construct.offset_plane, construct.plane_angle, construct.midplane"
  check_buttons "$layout" MESH/INSERT "insert.mesh"
  check_buttons "$layout" MESH/REPAIR "solid.mesh_repair, solid.mesh_decimate, solid.mesh_smooth, solid.mesh_remove"
  check_buttons "$layout" MESH/MODIFY \
    "solid.mesh_combine, solid.mesh_offset, solid.mesh_align, solid.mesh_plane_cut, solid.mesh_segment"
  check_buttons "$layout" MESH/CONVERT "solid.convert_mesh, solid.mesh_fit_surface, solid.mesh_section"
  check_buttons "$layout" MESH/CONSTRUCT "construct.offset_plane, construct.plane_angle, construct.midplane"
  check_buttons "$layout" "SHEET PARTS/CREATE" "sketch.create, sheet.face, sheet.flange, sheet.bend"
  check_buttons "$layout" "SHEET PARTS/MODIFY" "sheet.unfold, sheet.flat_pattern"
  check_buttons "$layout" "SHEET PARTS/RULES" "sheet.rules"
  check_buttons "$layout" "SHEET PARTS/INSPECT" "sheet.folding"
  check_buttons "$layout" SOLID/ASSEMBLE "solid.new_component, assemble.joint, assemble.constraint_one, assemble.mode"
  check_buttons "$layout" ASSEMBLY/ASSEMBLE "$ASSEMBLY_BUTTONS"
  check_buttons "$layout" ASSEMBLY/INSPECT "inspect.measure, assemble.motion_study"
  check_buttons "$layout" ASSEMBLY/INSERT "insert.library_component, insert.component"
  check_buttons "$layout" MANAGE/PARAMETERS "solid.parameters, manage.favorite_parameters"
  check_buttons "$layout" MANAGE/CONFIGURATIONS "solid.configurations"
  check_buttons "$layout" MANAGE/MATERIALS "solid.materials, solid.appearances"
  check_buttons "$layout" MANAGE/LIBRARIES "tools.library_parts, tools.publish_library, tools.library_manager"
  check_buttons "$layout" MANAGE/SHARE "cloud.publish_design"
  check_buttons "$layout" MANAGE/RULES "sheet.rules, manage.plastic_rules"
  check_buttons "$layout" MANAGE/DESIGN "manage.recompute_all, manage.units, manage.export_on_save, file.design_properties, file.optimize_design"
  check_menu "$layout" SOLID/MODIFY "$MODIFY"
  check_menu "$layout" SOLID/CONSTRUCT "$CONSTRUCT"
  check_menu "$layout" SOLID/INSPECT "$INSPECT"
  check_menu "$layout" SOLID/INSERT "$INSERT"
  check_menu "$layout" SURFACE/CREATE "$SURFACE_CREATE"
  check_menu "$layout" SURFACE/MODIFY "$SURFACE_MODIFY"
  check_menu "$layout" SURFACE/CONSTRUCT "$SURFACE_CONSTRUCT"
  # A group of one command (mitcad#5947): a plain caption, no menu.
  ui_expect_log "Ribbon group MESH/INSERT caption plain: one command" "$layout: the MESH/INSERT caption plain"
  check_menu "$layout" MESH/REPAIR "$MESH_REPAIR"
  check_menu "$layout" MESH/MODIFY "$MESH_MODIFY"
  check_menu "$layout" MESH/CONVERT "$MESH_CONVERT"
  check_menu "$layout" MESH/CONSTRUCT "$CONSTRUCT"
  check_menu "$layout" "SHEET PARTS/CREATE" "$SHEET_CREATE"
  check_menu "$layout" "SHEET PARTS/MODIFY" "$SHEET_MODIFY"
  check_menu "$layout" "SHEET PARTS/RULES" "$RULES"
  check_menu "$layout" "SHEET PARTS/CONSTRUCT" "$CONSTRUCT"
  check_menu "$layout" SOLID/ASSEMBLE "$ASSEMBLE"
  check_menu "$layout" ASSEMBLY/ASSEMBLE "$ASSEMBLE"
  check_menu "$layout" ASSEMBLY/INSPECT "$ASSEMBLY_INSPECT"
  check_menu "$layout" ASSEMBLY/INSERT "$ASSEMBLY_INSERT"
  check_menu "$layout" MANAGE/MATERIALS "$MATERIALS"
  check_menu "$layout" MANAGE/LIBRARIES "$LIBRARIES"
  check_menu "$layout" MANAGE/SHARE "$SHARE"
  check_menu "$layout" MANAGE/RULES "$MANAGE_RULES"
  check_menu "$layout" MANAGE/DESIGN "$DESIGN"
}

ui_start_display
# One pass a run: Floating in the test's own, Docked in its Docked run; the
# start leaves the layout to the run (ui_start_app). With a start for each
# layout the test's own run checked Floating twice, once under Docked's name
# (mitcad#7881), so each pass checks which layout it got.
for layout in Docked Floating; do
  ui_layout_pass "$layout" || continue
  ui_start_app
  ui_expect_log "Chrome: ${layout,,}" "$layout: the window in that layout"
  check_layout "$layout"
  ui_stop_app
done

ui_finish "UI solid menus test"
