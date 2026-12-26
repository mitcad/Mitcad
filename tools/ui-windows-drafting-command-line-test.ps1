# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-command-line.mitcad-ui tools/ui-scripts/drafting-command-line.json
# The 2D drafting command line under a drawing's sheet (mitcad#4735) in the
# build VM: the steps tools/ui-scripts/drafting-command-line.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/drafting-command-line.json:
# Drawing1 with one A3 sheet), with an alias file of the test's own
# (`ln, line`, given by MITCAD_DRAFTING_ALIASES): the alias typed starts
# Line, typed points draw segments, U takes one back, Enter ends the
# command as one undo step, Enter again starts it again and Esc ends it;
# Line's option Close typed (`c`) after three points draws the segment
# back to the first point and ends the command, one undo step.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-command-line-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-command-line'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-command-line.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The user's alias file: a comment and one alias of the user's own.
$aliases = Join-Path $work 'drafting-aliases.txt'
[IO.File]::WriteAllText($aliases, "; the test's aliases`nln, line`n")
$env:MITCAD_DRAFTING_ALIASES = $aliases
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-command-line.mitcad-ui'
Ui-StartApp 'drafting-command-line' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting command line driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting command line driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting commands: Line, L, LN, Zoom, Z, Pan, P, Grip Edit, Polyline, PL, Circle, C, Arc, A, Rectangle, REC, Polygon, POL, Ellipse, EL, Spline, SPL, Point, PO, Construction Line, XL, Ray, Donut, DO, Revision Cloud, Wipeout, Erase, E, Move, M, Copy, CO, Rotate, RO, Scale, SC, Mirror, MI, Stretch, S, Align, AL, Array, AR, Draw Order, DR, Offset, O, Trim, TR, Extend, EX, Fillet, F, Chamfer, CHA, Break, BR, Break at Point, Join, J, Block, B, Insert, I, Insert Array, Attribute Definition, ATT, Edit Attributes, ATE, Explode, X, Lengthen, LEN, Text, DT, Multiline Text, T, Leader, LE, Multileader, MLD, Table, TB, Text Style, ST, Edit Text, ED, Hatch, H, Gradient, GD, Edit Block, BE, Close Block, BC, Measure, MEA, Distance, DI, Area, AA, List, LI, LS, CopyClip, CopyBase, PasteClip, Annotation Scale, Object Scale, Add Current Scale, Remove Current Scale, Reset Annotation Positions, Scale List, UCS, UCS Icon, UCSICON, Linear, DLI, Aligned, DAL, Angular, DAN, Radius, DRA, Diameter, DDI, Ordinate, DOR, Baseline, DBA, Continue, DCO, Arc Length, DAR, Dimension Style, D, DST, Dimension Override, DOV, Geometric Constraint, GCON, Dimensional Constraint, DCON, Delete Constraints, DELCON, Constraint Bar, CBAR, Dynamic Constraint Display, DCDISPLAY, Attach External Reference, XA, External References, XR, Visibility State, Plot, PRINT, Purge, PU, Audit, Overkill, Dynamic Value, Line Type, LT, Match Properties, MA, Units, UN, Variable, SET, U, Undo, Redo, Quick Select, Select Similar, Select, Layer, LA, Thaw All Layers, Turn All Layers On, Layer Off, Layer Freeze, Layer Lock, Layer Unlock, Layer Delete, Layer Merge, Change to Current Layer, Boundary, BO, Region, REG, Union, UNI, Subtract, SU, Intersect, IN, Attach Image, IAT, Image Clip, ICL, Image Adjust, Image Frame, Transparency, Attach PDF, PDF Clip, PDF Adjust, Underlay Layers, PDF Object Snap, Edit Spline, SPE, Edit Polyline, PE, Write Block, W, Convert Plot Styles, Recover, Clip External Reference, XC, Clip Frame, Open Reference, Edit Reference, Close Reference, View, V, Sketch Dimension, Add Symbol, SY' 'the alias file gave completion the user''s alias'
Ui-ExpectLog '"undo":"Line in the paper space of Sheet1 of Drawing1"' 'Enter ended Line as one undo step'
Ui-ExpectLog '"ended":"cancelled"' 'Esc ended the command started again'
Ui-ExpectLog 'TestDriver: model text entity.end = [100,20]' 'Close drew the segment back to the first point'
Ui-ExpectLog 'TestDriver: done' 'the command line took the typed command, points, U, Enter, Esc and Close'
Ui-StopApp
Write-Host 'PASS: drafting command line'
