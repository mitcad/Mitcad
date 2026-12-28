# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependenciesDialog.hpp app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp app/browser/TimelineHistoryList.cpp app/browser/TimelineWidget.cpp core/model-commands/src/document/dependencies.rs core/model-api/src/dependencies.rs app/MainWindowUsedGeometry.cpp app/framework/BodyParts.cpp app/view/FramedCorners.hpp app/view/ViewReveal.cpp core/model-commands/src/document/dependency_geometry.rs tools/cli tools/ui-scripts/dependencies.mitcad-ui tools/ui-scripts/dependencies.json tools/ui-scripts/dependencies-assembly.json
# Dependencies... (mitcad#5752, GitHub mitcad/Mitcad#1809; mitcad#5799) in
# the build VM, as tools/ui-dependencies-test.sh on Linux: the shared steps
# tools/ui-scripts/dependencies.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/dependencies.json), in the Floating and the
# Docked layout. From Extrude1's Timeline cell, Body1's Browser row and the
# view's menu on a face of Body1, the window lists Sketch1 above Extrude1
# and Fillet1 below it, highlights the chosen row and ends the highlight
# when it closes; an Undo and a recompute while it is open leave no row
# and no highlight of an object that is gone; the view is zoomed, panned
# and turned beside the open window, Fit and F6 frame the chosen row's
# object, and Edit opens the editor once the window has closed
# (mitcad#6964); the same from the History list's row. A row whose
# dependency names geometry highlights only that and the view frames it
# (mitcad#7005): a fillet's edge, a constraint's faces and a sketch's face
# in a second design (dependencies-assembly.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-dependencies-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-dependencies'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$made = Join-Path $work 'dependencies.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/dependencies.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/dependencies-assembly.json') --save (Join-Path $work 'dependencies-assembly.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the assembly was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_ORIENTATION_CUBE = '1' # the cube's places, for the clicks on it
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/dependencies.mitcad-ui'

# The steps on a fresh copy of the design, in one layout.
function Run-Layout([string]$Layout) {
  $design = Join-Path $work "dependencies-$Layout.mitcad"
  Copy-Item -Force $made $design
  Ui-StartApp "dependencies-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "dependencies driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "dependencies driver failed (exit code $exitCode, $Layout)"
  }
  Ui-ExpectLog 'Dependencies of Extrude1: 1 parent(s), 1 child(ren)' "Extrude1's parents and children ($Layout)"
  Ui-ExpectLog 'Dependencies highlight cleared' "the highlight ends with the window ($Layout)"
  Ui-ExpectLog 'Dependencies of Extrude1: 1 parent(s), 2 child(ren)' "Fillet2 listed before the Undo ($Layout)"
  Ui-ExpectLog 'Dependencies refreshed: the design changed' "the window read the design again after the Undo and the recompute ($Layout)"
  Ui-ExpectLog 'Dependencies fit Fillet1' "Fit on the chosen row ($Layout)"
  Ui-ExpectLog 'Dependencies fit Far:1' "Fit on a component off the screen ($Layout)"
  Ui-ExpectLog 'Timeline presentation: history list' "the History list's row ($Layout)"
  Ui-ExpectLog 'Dependencies highlight Base2 in Cross: 1 faces, 0 edges' "a constraint's input row highlights its face ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "Dependencies... from the Timeline, the Browser, the view, the History list, with an Undo and a recompute, the view navigated and fitted beside the window ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: Dependencies of a design object'
