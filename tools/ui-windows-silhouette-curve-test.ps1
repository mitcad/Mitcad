# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SilhouetteCurveCommand.cpp core/model/src/features/silhouette_curve.rs geometry/src/face_outline.cpp geometry/src/isocline_fit.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/silhouette-curve.mitcad-ui tools/ui-scripts/silhouette-curve.json
# Silhouette Curve's panel (mitcad#7003) in the build VM, as
# tools/ui-silhouette-curve-test.sh on Linux: the shared steps
# tools/ui-scripts/silhouette-curve.mitcad-ui on the lying cylinder that
# mitcad-cli makes (tools/ui-scripts/silhouette-curve.json). The side and
# the Z axis picked, a draft angle of 3 degrees, Flip, OK; reopened, the
# angle back to 0, OK.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-silhouette-curve-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-silhouette-curve'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'silhouette-curve.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/silhouette-curve.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/silhouette-curve.mitcad-ui'
Ui-StartApp 'silhouette-curve' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'silhouette-curve driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "silhouette-curve driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'draft angle 3 deg, flipped' 'the flipped curve at 3 degrees was added'
Ui-ExpectLog 'Edited F2' 'the reopened curve was set back to the silhouette'
Ui-ExpectLog 'TestDriver: done' 'Silhouette Curve (mitcad#7003): every step of the script'
Ui-StopApp
Write-Host 'PASS: Silhouette Curve (mitcad#7003)'
