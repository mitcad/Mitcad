# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowOrigin.cpp app/MainWindowActivate.cpp app/OcctViewer.cpp
# check-all sources: app/browser/ComponentOrigin.cpp app/browser/BrowserPanel.cpp app/browser/ActivateQuestion.cpp
# check-all sources: app/framework/CommandSession.cpp app/commands/ConstructCommands.cpp tools/cli
# The active component's origin (mitcad#3322) in the build VM, as
# tools/ui-component-origin-test.sh on Linux: the shared steps
# tools/ui-scripts/component-origin.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/component-origin.json: A:1 turned 45 degrees about
# Z and moved 4 mm up, A active): Create Sketch draws A's origin where A:1
# places it, the root's pale, and a click on XZ gives a sketch in the plane
# drawn, the view along its normal; Offset Plane on that XZ lies where its
# preview drew it; with Root active the design's origin as before; A:1's
# own Origin folder in the Browser picks A's XZ.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-component-origin-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-component-origin'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'component-origin.mitcad'
$output = & $Cli 'run' (Join-Path $PSScriptRoot 'ui-scripts/component-origin.json') '--save' $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli run component-origin.json: $($output -join ' / ')" }

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_LOG_PICKS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/component-origin.mitcad-ui'
Ui-StartApp 'component-origin' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'component origin driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "component origin driver failed (exit code $exitCode)"
}
Ui-ExpectLog "Origin drawn: A's at O1, the root's pale" "A's origin drawn at A:1, the root's pale"
Ui-ExpectLog 'Sketch frame in the design (at O1): origin (0.000000, 0.000000, 4.000000), normal (0.707107, -0.707107, 0.000000)' 'the sketch lies in the XZ plane drawn for A'
Ui-ExpectLog 'in the design: origin (-7.07107, 7.07107, 4), normal (-0.707107, 0.707107, 0)' "the offset plane where its preview was, 10 mm from A's XZ"
Ui-ExpectLog 'Sketch frame in the design: origin (0.000000, 0.000000, 0.000000), normal (0.000000, ' "with Root active a sketch on the design's XZ"
Ui-ExpectLog 'TestDriver: done' "the active component's origin drawn and picked where it is"
Ui-StopApp
Write-Host 'PASS: component origin'
