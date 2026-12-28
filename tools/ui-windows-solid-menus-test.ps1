# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Command.hpp app/MainWindow.cpp
# check-all sources: app/commands/ModifyCommands.cpp app/commands/SheetCommands.cpp app/MainWindowSheet.cpp
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/ConstructCommands.cpp
# check-all sources: app/commands/JointCommands.cpp app/commands/PrimitiveCommands.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/web/MainWindowWeb.cpp
# check-all sources: app/resources/layout/default.json app/framework/CommandLayout.cpp app/commands/InspectCommands.cpp
# The modelling tabs' menus in their sections (mitcad#1778, mitcad#1975)
# in the build VM (tools/ui-windows-lib.ps1 says how the input is posted),
# in the Docked and the Floating layout, as tools/ui-solid-menus-test.sh
# does on Linux: SOLID's MODIFY, ASSEMBLE (mitcad#2859), CONSTRUCT, INSPECT
# and INSERT, SURFACE's CREATE, MODIFY and CONSTRUCT, SHEET PARTS's CREATE,
# MODIFY, RULES and CONSTRUCT (mitcad#3955), MESH's INSERT, REPAIR, MODIFY,
# CONVERT and CONSTRUCT (mitcad#5250), ASSEMBLY's ASSEMBLE (mitcad#2690), INSPECT
# (mitcad#7585) and INSERT (mitcad#2859) and MANAGE's MATERIALS, LIBRARIES, SHARE,
# RULES and DESIGN as they open, every entry
# in its place and a separator ("-") between two sections
# (app/COMMANDS.md, "Sections"), so that a command registered out of its
# section's place fails here; and each group's own buttons in the menu's
# order, as the ribbon logs them when it makes the group ("Ribbon group
# SOLID/MODIFY buttons: ...").
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-solid-menus-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-solid-menus'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
# The whole layout: MitCad Cloud's entries too, available whatever this
# computer's preference says (mitcad#2988).
$env:MITCAD_CLOUD_AVAILABLE = '1'

Ui-Init $App $Out $QtBin @{} -StepPause 0
# Session 0's window is about 1028 px wide: Build and Make's 3D Print,
# Laser and CNC, which this test does not open, are hidden (the tabs' menu, mitcad#1975; the user's layout
# layer), so that the Floating title row keeps every tab it clicks, Manage
# the last, in sight beside the title row's other controls.
Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @(
  '[commandLayout]',
  'user="{\"version\":1,\"changes\":[],\"hiddenTabs\":[\"BUILD\",\"MAKE_PRINT\",\"MAKE_LASER\",\"MAKE_CNC\"]}"')

# The menus' entries ("..." in the source is the ellipsis character, as
# the menus show it: this file stays ASCII for Windows PowerShell).
$e = [string][char]0x2026
$construct = 'Offset Plane | Plane at Angle | Tangent Plane | Midplane | Plane Through Two Edges' +
  ' | Plane Through Three Points | Plane Tangent to Face at Point | Plane Perpendicular to Face at Point | Plane Along Path' +
  ' | Plane Through Edge and Point | Plane Normal to Path at Point | Offset Plane Through Point' +
  ' | Coordinate System' +
  ' | - | Axis Through Cylinder/Cone/Torus | Axis Perpendicular at Point' +
  ' | Axis Through Two Planes | Axis Through Two Points | Axis Through Edge' +
  ' | Axis Parallel Through Point | Axis Perpendicular to Face at Point' +
  ' | - | Point at Vertex | Point Through Two Edges | Point Through Three Planes' +
  ' | Point at Center of Circle/Sphere/Torus | Point at Edge and Plane | Point Along Path' +
  ' | Point Offset from Plane or Face | Points from Coordinates' +
  ' | Point at Body Center of Mass'
$rules = 'Sheet Rules | Edit Sheet Rules'
$assemble = ('New Component | Replace Component...' +
  ' | - | Joint | As-Built Joint | Joint Origin | Rigid Group | Constraint | Constraint Set | Pocket Insert' +
  ' | - | Drive Joint | Motion Link | Contact Set | Pose Component | Capture Position | Show Position' +
  ' | - | Let It Hang | - | Animate Joint | Explode... | - | Mode').Replace('...', $e)
# The menus by TAB/GROUP, the tabs in their order.
$menus = [ordered]@{
  'SOLID/MODIFY' = 'Press Pull | Fillet | Chamfer | Router Edge | Shell | Knurl | Draft' +
    ' | - | Offset Face | Move Face | Replace Face | Fill Cavity | Split Face | Delete Face' +
    ' | - | Combine | Split Body | Panelize | Scale | Wrap Body' +
    ' | Mesh > [Convert Mesh | Mesh Section | Repair Mesh | Decimate Mesh | Remove Region | Segment Mesh | Fit Surface' +
    ' | Smooth Mesh | Combine Meshes | Offset Mesh | Align Mesh | Plane Cut]' +
    ' | - | Move/Copy | Clone Body | Align' +
    ' | - | Kerf Cuts | Bend Board | Flatten Board | Bend Again | Living Hinge | Joinery > [Dogbone | Mortise and Tenon]' +
    ' | - | Material | Appearance'
  'SOLID/ASSEMBLE' = $assemble
  'SOLID/CONSTRUCT' = $construct
  'SOLID/INSPECT' = 'Measure | Interference | Motion Study... | Tolerance Stack | Manufacturing Check | Section Analysis | Print Analysis | Draft Analysis | Symmetry Check | Point Cloud Deviation | Minimum Radius | Continuity Analysis | Minimum Distance | Accessibility Analysis | Thickness Analysis | Zebra | Curvature Map | Isocurve Analysis | Environment Map | Surface Type Analysis | Curvature Comb | Check Geometry | Physical Properties | Center of Mass | Add Comment'.Replace('...', $e)
  'SOLID/INSERT' = ('Insert from Library | Insert Component | From an Open Design... | Component from Web... | Insert Board...' +
    ' | - | Import... | Insert Mesh | - | Insert DXF | Insert SVG | Insert Points' +
    ' | - | Image Reference | Point Cloud | - | Decal').Replace('...', $e)
  'SURFACE/CREATE' = 'Create Sketch | - | Surface Extrude | Surface Revolve | Surface Sweep | Surface Loft | Surface Helix' +
    ' | - | Patch | Ruled Surface | Boundary Surface | Blend Surface | - | Offset Surface | Midsurface' +
    ' | - | Reference Geometry | Reference Edges'
  'SURFACE/MODIFY' = 'Trim | Untrim | Extend | - | Stitch | Unstitch | Flatten | Reverse Normal | - | Match Surface | Fair Surface | Rebuild Surface' +
    ' | - | Thicken | Boundary Fill'
  'SURFACE/CONSTRUCT' = $construct + ' | - | New Construction Set | Deactivate Construction Set'
  'MESH/REPAIR' = 'Repair Mesh | Decimate Mesh | Smooth Mesh | Remove Region'
  'MESH/MODIFY' = 'Combine Meshes | Offset Mesh | Align Mesh | Plane Cut | Segment Mesh'
  'MESH/CONVERT' = 'Convert Mesh | Fit Surface | Mesh Section'
  'MESH/CONSTRUCT' = $construct
  'SHEET PARTS/CREATE' = 'Create Sketch | - | Face | Flange | Contour Flange | Hem | Convert to Sheet Metal | Insert Sheet Parts... | Lofted Flange | Contour Roll | Swept Flange | - | Bend | Fold | Jog | Bump Bending'.Replace('...', $e)
  'SHEET PARTS/MODIFY' = ('Sheet Cut | Perforate | Bead | Extend | Punch' +
    ' | - | Corner Relief | Corner Round | Corner Chamfer | Corner Seam | Rip' +
    ' | - | Unfold | Refold | Flat Pattern | Show Flat Pattern | Bend Order' +
    ' | - | Export Flat Pattern... | Create Drawing of Flat Pattern... | Export Bend Table... | Send to JLCCNC Sheet Metal...').Replace('...', $e)
  'SHEET PARTS/RULES' = $rules
  'SHEET PARTS/CONSTRUCT' = $construct
  'ASSEMBLY/ASSEMBLE' = $assemble
  'ASSEMBLY/INSPECT' = ('Measure | Interference | Motion Study... | Minimum Distance | Tolerance Stack | Manufacturing Check' +
    ' | - | Section Analysis | - | Physical Properties | Center of Mass | - | Add Comment').Replace('...', $e)
  'ASSEMBLY/INSERT' = ('Insert from Library | Insert Component | Place Component | - | From an Open Design...' +
    ' | Component from Web... | - | Components in This Design...').Replace('...', $e)
  'MANAGE/MATERIALS' = 'Edit Materials... | Edit Appearances...'.Replace('...', $e)
  'MANAGE/LIBRARIES' = 'Components in This Design... | Publish to Library... | Library Manager...'.Replace('...', $e)
  'MANAGE/SHARE' = 'Publish Design to MitCad Cloud... | Web Viewer... | Update Web Viewer'.Replace('...', $e)
  'MANAGE/RULES' = $rules + ' | - | Plastic Rules'
  'MANAGE/DESIGN' = 'Recompute All | Units... | Export on Save... | - | Design Properties... | Optimize Design...'.Replace('...', $e)
}
# The groups' own buttons, in the menus' order.
$buttons = [ordered]@{
  'SOLID/MODIFY' = 'solid.press_pull, solid.fillet, solid.chamfer, solid.shell, solid.knurl'
  'SOLID/ASSEMBLE' = 'solid.new_component, assemble.joint, assemble.constraint_one, assemble.mode'
  'SOLID/CONSTRUCT' = 'construct.offset_plane, construct.plane_angle, construct.midplane'
  'SOLID/INSPECT' = 'inspect.measure, inspect.section'
  'SOLID/INSERT' = 'insert.library_component'
  'SURFACE/CREATE' = 'sketch.create, surface.extrude, surface.patch'
  'SURFACE/MODIFY' = 'surface.trim, surface.thicken'
  'SURFACE/CONSTRUCT' = 'construct.offset_plane, construct.plane_angle, construct.midplane'
  'MESH/INSERT' = 'insert.mesh'
  'MESH/REPAIR' = 'solid.mesh_repair, solid.mesh_decimate, solid.mesh_smooth, solid.mesh_remove'
  'MESH/MODIFY' = 'solid.mesh_combine, solid.mesh_offset, solid.mesh_align, solid.mesh_plane_cut, solid.mesh_segment'
  'MESH/CONVERT' = 'solid.convert_mesh, solid.mesh_fit_surface, solid.mesh_section'
  'MESH/CONSTRUCT' = 'construct.offset_plane, construct.plane_angle, construct.midplane'
  'SHEET PARTS/CREATE' = 'sketch.create, sheet.face, sheet.flange, sheet.bend'
  'SHEET PARTS/MODIFY' = 'sheet.unfold, sheet.flat_pattern'
  'SHEET PARTS/RULES' = 'sheet.rules'
  'SHEET PARTS/INSPECT' = 'sheet.folding'
  'ASSEMBLY/ASSEMBLE' = 'solid.new_component, assemble.joint, assemble.as_built_joint, assemble.joint_origin' +
    ', assemble.rigid_group, assemble.constraint_one, assemble.drive_joint, assemble.animate_joint, assemble.explode, assemble.mode'
  'ASSEMBLY/INSPECT' = 'inspect.measure, assemble.motion_study'
  'ASSEMBLY/INSERT' = 'insert.library_component, insert.component'
  'MANAGE/PARAMETERS' = 'solid.parameters, manage.favorite_parameters'
  'MANAGE/CONFIGURATIONS' = 'solid.configurations'
  'MANAGE/MATERIALS' = 'solid.materials, solid.appearances'
  'MANAGE/LIBRARIES' = 'tools.library_parts, tools.publish_library, tools.library_manager'
  'MANAGE/SHARE' = 'cloud.publish_design'
  'MANAGE/RULES' = 'sheet.rules, manage.plastic_rules'
  'MANAGE/DESIGN' = 'manage.recompute_all, manage.units, manage.export_on_save, file.design_properties, file.optimize_design'
}

function Round([string]$Layout, [string]$Chrome) {
  Write-Host "--- The $Layout layout"
  Ui-StartApp "solid-menus-$Chrome" @("--chrome=$Chrome")
  Ui-Step 'the SOLID tab'                  { Ui-ClickTab 'SOLID' }
  $shown = 'SOLID'
  foreach ($place in $buttons.Keys) {
    Ui-ExpectLog "Ribbon group $place buttons: " "${Layout}: the $place group's buttons logged"
    $logged = "$(Ui-LastMatch ("Ribbon group $place buttons: (.*)" + '$'))"
    if ($logged -ne $buttons[$place]) { Ui-Fail "${Layout}: the $place buttons are '$logged', not '$($buttons[$place])'" }
    Write-Host "ok   ${Layout}: the $place buttons $logged"
  }
  # A group of one command has a plain caption that opens no menu
  # (mitcad#5947): Mesh's Insert, its one command its button.
  Ui-ExpectLog 'Ribbon group MESH/INSERT caption plain: one command' "${Layout}: the MESH/INSERT caption plain"
  Write-Host "ok   ${Layout}: the MESH/INSERT caption plain"
  # Session 0 may close a popup at once, after it logged its entries
  # (ui-windows-lib.ps1); Esc closes one that stays open. A group's menu
  # opens from its tab, shown first.
  foreach ($place in $menus.Keys) {
    $tab = $place.Split('/')[0]
    if ($tab -ne $shown) {
      Ui-Mark
      Ui-Step "the $tab tab"               { Ui-ClickTab "$tab" }
      Ui-ExpectNew "Ribbon tab shown: $tab" "${Layout}: the $tab tab shown"
      $shown = $tab
    }
    Ui-Mark
    Ui-Step "the $place menu"              { Ui-ClickLogged "Ribbon $place" }
    Ui-ExpectNew "Ribbon menu ${place}: " "${Layout}: the $place menu opened"
    Ui-Step 'close it (Esc)'               { Ui-Key 'Escape' }
    Ui-Sync
    $menu = "$(Ui-LastMatch ("Ribbon menu ${place}: (.*)" + '$'))"
    if ($menu -ne $menus[$place]) { Ui-Fail "${Layout}: the $place menu is '$menu', not '$($menus[$place])'" }
    Write-Host "ok   ${Layout}: the $place menu in its sections"
  }
  Ui-StopApp
}

Round 'Docked' 'docked'
Round 'Floating' 'floating'

Ui-Finish 'UI Windows solid menus test'
