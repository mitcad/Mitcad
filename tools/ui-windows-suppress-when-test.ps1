# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/FormulaEditor.cpp core/model/src/document/bindings.rs
# check-all sources: core/model-api/src/formula_help.rs tools/cli
# Suppress When on a linked design's feature (mitcad#7370, GitHub
# mitcad/Mitcad#2038) in the build VM, as tools/ui-suppress-when-test.sh on
# Linux: the shared steps tools/ui-scripts/suppress-when.mitcad-ui and, on
# the design they save, suppress-when-reopened.mitcad-ui: the condition is
# kept while it gives 0, Wedge suppresses Base11, Forks restores it and 1
# suppresses it at once.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-suppress-when-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-suppress-when'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$linked = Join-Path $work 'armour.mitcad'
$design = Join-Path $work 'robot.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/suppress-when-part.json') --save $linked
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the linked design was not made' }
# Made in the linked design's folder: the link is armour.mitcad.
Push-Location $work
try {
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/suppress-when.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
} finally {
  Pop-Location
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($name in @('suppress-when', 'suppress-when-reopened')) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--no-recovery', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${name}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  Ui-StopApp
}
Write-Host 'PASS: a linked design''s feature follows its Suppress When condition'
