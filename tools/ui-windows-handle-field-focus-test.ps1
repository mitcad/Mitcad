# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ParameterField.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/handle-field-focus.json tools/ui-scripts/handle-field-focus-windows.mitcad-ui
# Numeric handles and their panel fields (mitcad#3828, mitcad#3918, GitHub
# mitcad/Mitcad#1322 and #1325) in the build VM, the steps 1, 2 and 4 of
# tools/ui-handle-field-focus-test.sh on Linux: the steps
# tools/ui-scripts/handle-field-focus-windows.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/handle-field-focus.json: a box, a
# plane 20 mm up and on it a sketch with a rectangle over the box), in the
# Floating and the Docked layout:
#   1. Extrude's Distance, Offset and Distance 2 arrows dragged and
#      released: each one's field takes the keyboard, and what is typed
#      then opens the value editor at the arrow, which Enter keeps.
#   2. A click on the Distance arrow opens the value editor in the 3D View
#      with its label highlighted; Enter keeps 14 mm and gives the field
#      the keyboard, which types 13 mm in the panel; Distance 2's editor
#      kept by a press in the view, which picks nothing; Esc puts the old
#      value back; a text that is no value is refused, an expression kept.
#   4. Revolve's Angle ring dragged: its field takes the keyboard, 60 typed
#      goes to the editor at the ring; the ring clicked: 45 and Enter.
# The origin is drawn as 100 mm squares centered on it, as in the Linux
# test, so that Revolve's Y axis is picked clear of the box.
# In Docked the view is 460 x 483 beside the docks and the fit leaves the
# box right of its middle: Extrude's Distance arrow stood at 544,322, on
# the orientation cube's Pan control (540,320), and its drag panned the view
# instead (0.93.0 Windows gate). The Docked run pans the view 10 % left and
# 8 % down before step 1 (Ui-StepsPannedBefore), the arrows then clear of
# the cube's corner; Floating's wide view needs no pan.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-handle-field-focus-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-handle-field-focus'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
Ui-OriginInMillimeters
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'handle-field-focus.mitcad'
$made = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/handle-field-focus.json') --save $design
if ($LASTEXITCODE -ne 0) {
  $made | ForEach-Object { Write-Host "     $_" }
  Ui-Fail 'the design was not made'
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$steps = Join-Path $PSScriptRoot 'ui-scripts/handle-field-focus-windows.mitcad-ui'
$panned = Ui-StepsPannedBefore 'handle-field-focus-windows.mitcad-ui' @(
  "# 1. Extrude: a released arrow gives its field the keyboard (GitHub #1322).")

foreach ($layout in @('floating', 'docked')) {
  $name = "handle-field-focus-$layout"
  $env:MITCAD_TEST_INPUT = if ($layout -eq 'docked') { $panned } else { $steps }
  Ui-StartApp $name @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(270000)) { Ui-Fail "${name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the driver failed (exit code $exitCode)"
  }
  if ((Ui-CountLog '(?m)^TestDriver: FAIL') -gt 0) { Ui-Fail "${name}: a step of the script failed" }
  Ui-ExpectLog 'Panel Extrude: the drag of distance gives its field the keyboard: ' "${layout}: a released Distance arrow gives its field the keyboard"
  Ui-ExpectLog 'Panel Extrude: the drag of start_offset gives its field the keyboard: ' "${layout}: a released Offset arrow gives its field the keyboard"
  Ui-ExpectLog 'Panel Extrude: the drag of distance2 gives its field the keyboard: ' "${layout}: a released Distance 2 arrow gives its field the keyboard"
  Ui-ExpectLog 'Value box Extrude distance closed: 14 mm' "${layout}: Enter in the editor at the clicked arrow keeps 14 mm"
  Ui-ExpectLog 'Value box Extrude distance2: a press in the view keeps it' "${layout}: a press in the view keeps the editor's value"
  Ui-ExpectLog 'Value box Extrude distance refused: 10 mm +' "${layout}: a text that is no value is refused"
  Ui-ExpectLog 'Value box Extrude distance closed: 10 mm + 5 mm' "${layout}: an expression is kept as typed"
  Ui-ExpectLog 'Panel Revolve: the drag of angle gives its field the keyboard: ' "${layout}: a released Angle ring gives its field the keyboard"
  Ui-ExpectLog 'Value box Revolve angle closed: 45' "${layout}: Enter in the editor at the clicked ring keeps 45 degrees"
  Ui-ExpectLog 'TestDriver: done' "${layout}: every step of the script"
  Ui-StopApp
}
Write-Host 'PASS: numeric handles hand the keyboard to their fields and open the value editor'
