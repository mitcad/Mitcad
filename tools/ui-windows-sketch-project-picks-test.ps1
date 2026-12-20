# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/sketch/SketchModel.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/view/ViewController.cpp
# check-all sources: core/model/src/document/projection_link.rs core/sketch/src/projection_link.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-project-picks.json
# Project applies each pick at once, and Projection Link of projected
# geometry (mitcad#3836, mitcad#3929), on Windows: the input script
# tools/ui-scripts/sketch-project-picks.mitcad-ui of
# tools/ui-sketch-project-picks-test.sh (Linux), unchanged, on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-project-picks.json), in the
# Floating and the Docked layout: two picks added at once with Project still
# on, the first picked again taken back without what the second uses, Esc
# keeping what was added, Undo and Redo a step each; the context menu's
# Projection Link off and on; Preferences > Sketch's Link projected geometry
# by default off giving a pick that keeps its place and links later; a
# plain right-click and another sketch tool ending Project. The script's
# keys and right-clicks go through the app's test driver, as on Linux, so
# nothing of it changes here. The setting is saved and read again by the
# second layout's run (one settings folder, Ui-Init's).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-project-picks-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-project-picks'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_INPUT = (Join-Path $PSScriptRoot 'ui-scripts/sketch-project-picks.mitcad-ui')
$env:MITCAD_TEST_STEP_MS = '100'

# Run-Picks name chrome: the script's steps in one layout, on a new copy of
# the design in a folder of its own. The script ends with the preference on
# again, as the next layout starts. A failed layout ends the test (Ui-Fail),
# as on Linux: the next one would start from what it left.
function Run-Picks([string]$Name, [string]$Chrome) {
  Write-Host "=== Project picks, $Name"
  $files = Join-Path $script:UiOut $Name
  New-Item -ItemType Directory -Force $files | Out-Null
  $env:MITCAD_TEST_WORK = $files
  $design = Join-Path $files 'project-picks.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-project-picks.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${Name}: the design was not made" }
  Ui-StartApp "project-picks-$Name" @('--ui=qt', '--no-mcp', "--chrome=$Chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${Name}: the Project picks driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the Project picks driver failed (exit code $exitCode)"
  }
  if ("$(Ui-LogText)" -match '(?m)^TestDriver: FAIL') { Ui-Fail "${Name}: a failed driver step" }
  Ui-ExpectLog 'Closed Project after 3' "${Name}: two picks added and one taken back, Esc keeping them"
  Ui-ExpectLog 'Projection Link off: ' "${Name}: the context menu's Projection Link turns the link off"
  Ui-ExpectLog 'Sketch right-click: Esc of Project' "${Name}: a plain right-click ends Project"
  Ui-ExpectLog 'Preferences: link projected geometry by default off' "${Name}: the preference turned off in Preferences"
  Ui-ExpectLog 'TestDriver: done' "${Name}: Project's picks applied at once, Projection Link both ways"
  Ui-StopApp
}

Run-Picks 'Floating' 'floating'
Run-Picks 'Docked' 'docked'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Write-Host 'PASS: UI sketch Project picks'
