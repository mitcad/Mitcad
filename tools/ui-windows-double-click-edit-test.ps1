# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowFlexEdit.cpp app/MainWindowContextMenu.cpp app/framework/TestDriver.cpp app/framework/CardSecondPress.cpp tools/cli
# A double-click in the 3D view edits the feature that made the item
# (mitcad#4143) in the build VM, as tools/ui-double-click-edit-test.sh on
# Linux: the shared steps tools/ui-scripts/double-click-edit.mitcad-ui on
# the design that mitcad-cli makes (tools/ui-scripts/double-click-edit.json):
# a single click on the box's top face only selects it; a double-click
# there opens Extrude's edit panel, one on the fillet's face Fillet's, and
# Esc closes each with the model unchanged; a double-click on the Flex item
# still opens its own edit session. Shift+double-click opens the sketch of
# the feature that made a face (mitcad#5089): Sketch1 from the top face, a
# menu of the sweep's two sketches, nothing from the fillet's face; the
# context menu offers Edit Sketch on them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-double-click-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-double-click-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'double-click-edit.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/double-click-edit.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/double-click-edit.mitcad-ui'
Ui-StartApp 'double-click-edit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(330000)) { Ui-Fail 'double-click edit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "double-click edit driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Double-click on an item of F2 opens Edit Extrude1' 'a double-click on the top face opened Extrude'
Ui-ExpectLog 'Editing F2 with Extrude' 'Extrude''s edit panel opened'
Ui-ExpectLog 'Double-click on an item of F3 opens Edit Fillet1' 'a double-click on the fillet''s face opened Fillet'
Ui-ExpectLog 'Editing F3 with Fillet' 'Fillet''s edit panel opened'
Ui-ExpectLog 'Flex: double-click on F4 opens its edit session' 'the Flex item opened its own session'
Ui-ExpectLog 'Shift+double-click on an item of F2 opens sketch F1' 'Shift+double-click on the top face opened Sketch1'
Ui-ExpectLog 'Editing sketch F1 (Sketch1)' 'Sketch1 opened in sketch mode'
Ui-ExpectLog 'Shift+double-click on an item of F3: no sketch to open' 'Shift+double-click on the fillet''s face opened nothing'
Ui-ExpectLog 'Shift+double-click on an item of F7 opens sketch F6' 'the sweep''s sketch chosen from its menu opened'
Ui-ExpectLog 'Context menu Edit Sketch: Sketch2 | Sketch3' 'the context menu listed the sweep''s sketches'
Ui-ExpectLog 'TestDriver: done' 'a double-click in the view edits the feature'
Ui-StopApp
Write-Host 'PASS: A double-click in the 3D view edits the feature that made the item'
