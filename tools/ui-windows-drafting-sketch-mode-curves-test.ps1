# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json app/icons tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode's circle, arc, radius and angle on the Model tab
# (mitcad#6203), the shared steps
# tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui of
# tools/ui-drafting-sketch-mode-curves-test.sh: Equal, a radius and an
# angle, Esc in the middle of a tool, Undo and Redo, saved, opened again
# and the radius edited.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sketch-mode-curves-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sketch-mode-curves'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-mode-curves.mitcad-ui'
Ui-IconsOnly
foreach ($layout in @('floating')) {
  $work = Join-Path $script:UiOut "files-$layout"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'drafting.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sketch-mode.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  $env:MITCAD_TEST_WORK = $work
  Ui-StartApp "drafting-sketch-mode-curves-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "$($layout): the drafting Sketch Mode curves driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$($layout): the drafting Sketch Mode curves driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog '"ended":"cancelled"' "$($layout): Esc stopped a tool"
  Ui-ExpectLog '"cmd":"drafting_edit_constraint"' "$($layout): the radius edited after the design was opened again"
  Ui-ExpectLog 'TestDriver: done' "$($layout): the curves drawn, undone, redone, saved and opened again"
  Ui-StopApp
}
Write-Host 'PASS: drafting Sketch Mode curves'
