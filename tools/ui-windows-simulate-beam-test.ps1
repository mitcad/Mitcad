# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea
# The Simulate workspace's beams and shells (mitcad#3280) in the build VM, as
# tools/ui-simulate-beam-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-beam.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/simulate-beam.json): a study of a column made a
# beam in the Beam or Shell panel, Fixed, Gravity, Study Material, Check,
# Solve, Results.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-beam-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-beam'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-beam.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-beam.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-beam.mitcad-ui'
Ui-StartApp 'simulate-beam' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(480000)) { Ui-Fail 'simulate beam driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate beam driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Simulation bodies of Static1 as beam: F1.b0' 'the column made a beam'
Ui-ExpectLog 'Simulation solved Static1: 1 load case(s), solved' 'the beam study solved'
Ui-ExpectLog '1 member(s)' 'the beam''s line among the study''s glyphs'
Ui-ExpectLog ' axial_force, ' 'the beam''s axial force diagram shown'
Ui-ExpectLog 'TestDriver: done' 'study, beam, support, gravity, material, check, solve and results'
Ui-StopApp
Write-Host 'PASS: Simulate beams and shells'
