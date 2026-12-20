# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-snaps.mitcad-ui tools/ui-scripts/drafting-snaps.json
# 2D drafting snaps on a drawing's sheet (mitcad#4738) in the build VM:
# the steps tools/ui-scripts/drafting-snaps.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-snaps.json: Drawing1 with one
# A3 sheet and lines in its paper space): Line's end snapped to an
# intersection, a point tracked from two ends acquired by resting on them,
# and END typed at the point prompt snapping the next click to an end only
# and the click after to the running snaps again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-snaps-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-snaps'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-snaps.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-snaps.mitcad-ui'
Ui-StartApp 'drafting-snaps' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting snaps driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting snaps driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drafting snap click: intersection at 70,100' 'Line''s end snapped to the intersection'
Ui-ExpectLog 'Drafting snap click: tracking at 300,50 (2 acquired)' 'the point tracked from two acquired ends'
Ui-ExpectLog 'Drafting snap click: free at ' 'END snapped the next click to an end only'
Ui-ExpectLog 'Drafting snap click: intersection at 100,100' 'the click after END snapped to the running snaps again'
Ui-ExpectLog 'Drafting snap toggles: Snaps off, Ortho on, Polar on, Tracking off' 'F3, F8 and F11 turned the snaps, ortho and tracking'
Ui-ExpectLog 'Drafting snap toggle button: object_snaps on' 'the Snaps button turned the snaps on again'
Ui-ExpectLog 'TestDriver: done' 'the sheet took the snapped points'
Ui-StopApp
Write-Host 'PASS: drafting snaps'
