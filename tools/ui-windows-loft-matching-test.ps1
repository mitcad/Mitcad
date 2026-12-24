# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/SweepCommands.cpp app/commands/LoftPanelExtras.cpp app/commands/LoftEdit.cpp app/framework/Selection.cpp app/MainWindowSheet.cpp geometry/src/loft.cpp geometry/src/loft_skin.cpp geometry/src/skin.cpp core/model/src/features/loft.rs core/model/src/recompute.rs tools/cli tools/ui-scripts/loft-matching.mitcad-ui tools/ui-scripts/loft-matching.json
# Loft matching points, tangent sections, connection lines, section
# sketches and Surface Loft's Guide Type (mitcad#4669) in the build VM, as
# tools/ui-loft-matching-test.sh on Linux: the shared steps
# tools/ui-scripts/loft-matching.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/loft-matching.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-loft-matching-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-loft-matching'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'loft-matching.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/loft-matching.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/loft-matching.mitcad-ui'
Ui-StartApp 'loft-matching' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'loft matching driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "loft matching driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Edited F6' 'the surface loft with a kept match and a tangent section edited'
Ui-ExpectLog 'Surface Loft back from the sketch Sketch2' 'a section sketch opened while a saved loft is edited, and back'
Ui-ExpectLog 'Surface Loft back from the sketch Sketch4' 'a section sketch opened from the panel and back'
Ui-ExpectLog 'Added surface loft through 2 sections' 'a new surface loft along a Centerline added'
Ui-ExpectLog 'TestDriver: done' 'matching, tangent sections, connection lines and section sketches'
Ui-StopApp
Write-Host 'PASS: loft matching points, tangent sections, connection lines and section sketches'
