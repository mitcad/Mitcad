# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/commands/JointCommands.cpp app/commands/SketchCommands.cpp app/MainWindow.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchModel.cpp tools/cli
# Saved Positions of an assembly (mitcad#3705, follow-up of mitcad#3395), the
# steps of tools/ui-assembly-positions-test.sh
# (tools/ui-scripts/assembly-positions.mitcad-ui on the design
# tools/ui-scripts/assembly-positions.json makes) in the Floating and the
# Docked layout: the Browser's Positions folder (a row renamed, shown by a
# double-click, deleted and brought back by Undo, Capture Position from the
# folder's menu), Projection Position from a projected line's context menu,
# Project's Position chooser and Show Position's panel.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-assembly-positions'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/assembly-positions.json') --save (Join-Path $work 'positions.mitcad')
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design ($chrome)" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/assembly-positions.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "assembly-positions-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome",
    '--open', (Join-Path $work 'positions.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(360000)) { Ui-Fail "the assembly positions driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the assembly positions driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Renamed High to Top' "a Position renamed from its row's menu ($chrome)"
  Ui-ExpectLog 'Projection position: 1 projection(s) seen in position Top' `
    "Projection Position from the line's context menu ($chrome)"
  Ui-ExpectLog 'Projected 1 item(s)' "Project in a Position ($chrome)"
  Ui-ExpectLog 'Showed position Low' "a Position shown by a double-click on its row ($chrome)"
  Ui-ExpectLog 'Showed position Top' "Show Position's panel ($chrome)"
  Ui-ExpectLog 'Deleted position Top' "a Position deleted from its row's menu ($chrome)"
  Ui-ExpectLog 'Captured position Middle' "Capture Position from the folder's menu ($chrome)"
  Ui-ExpectLog 'TestDriver: quit' "the folder, the panels and the menus ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Assembly positions'
