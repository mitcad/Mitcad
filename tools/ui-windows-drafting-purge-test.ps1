# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_purge.rs core/drafting/src/command core/drafting/src/purge.rs core/drafting/src/audit.rs core/drafting/src/overkill.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-purge.mitcad-ui tools/ui-scripts/drafting-purge.json
# Purge, Audit and Overkill of 2D drafting (mitcad#4757) in the build VM:
# the steps tools/ui-scripts/drafting-purge.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-purge.json: Drawing1 with an
# unused layer and two overlapping lines on its sheet): Purge removes the
# layer, Audit checks the drawing and changes nothing, Overkill combines
# the lines, each with its report over the command line.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-purge-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-purge'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-purge.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-purge.mitcad-ui'
Ui-StartApp 'drafting-purge' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting purge driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting purge driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Panel Drafting result values: Purged = 1, Layers = 1' 'Purge''s report shown over the command line'
Ui-ExpectLog '"undo":"Purge in the paper space of Sheet1 of Drawing1"' 'Purge removed the unused layer as one undo step'
Ui-ExpectLog 'Panel Drafting result values: Defects found = ' 'Audit''s report shown'
Ui-ExpectLog 'Panel Drafting result values: Entities erased = 1, Duplicates = 0, Overlaps combined = 1' 'Overkill combined the overlapping lines'
Ui-ExpectLog 'TestDriver: model text entity.end = [400,40]' 'the line kept reaches over both'
Ui-ExpectLog 'TestDriver: done' 'purged, audited and overkilled'
Ui-StopApp
Write-Host 'PASS: drafting purge'
