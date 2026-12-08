# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PointCloudTools.cpp app/MainWindowPointCloudDisplay.cpp app/view/PointCloudDisplay.cpp
# check-all sources: app/view/PointCloudView.cpp app/browser/BrowserController.cpp
# check-all sources: tools/ui-scripts/point-cloud-display.mitcad-ui tools/ui-scripts/point-cloud-display.json
# Point Cloud Display (mitcad#3533) in the build VM, as
# tools/ui-point-cloud-display-test.sh on Linux: the shared steps
# tools/ui-scripts/point-cloud-display.mitcad-ui on the design mitcad-cli
# makes in the work folder (tools/ui-scripts/point-cloud-display.json): a
# block, a placed component with a sketch, an inclined construction plane
# and a cloud of 26 points. The panel sets point size, opacity and colors;
# its clip keeps the points in a box, about a face, an origin plane, the
# inclined plane and the placed sketch's plane while the sketch is edited;
# the Browser row turns the clip off and on; the cloud's points do not
# change.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-point-cloud-display-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-point-cloud-display'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'point-cloud-display.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/point-cloud-display.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the block, the component and the scan were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/point-cloud-display.mitcad-ui'
Ui-StartApp 'point-cloud-display' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail 'point cloud display driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "point cloud display driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Point clouds drawn: Scan 26 points (1 px, 50% opaque)' 'the look drawn'
Ui-ExpectLog 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip box on' 'the box clip kept'
Ui-ExpectLog 'Point cloud Scan clip off' 'the clip turned off from the Browser'
Ui-ExpectLog 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip plane on' 'the plane clip kept'
Ui-ExpectLog 'Point cloud display kept: Scan: 1 px, file colors, 50% opaque, clip sketch plane on' 'the sketch plane clip kept'
Ui-ExpectLog 'Point clouds wait for a sketch plane' 'the sketch plane clip waits after the sketch'
Ui-ExpectLog 'TestDriver: done' 'Point Cloud Display through the UI'
Ui-StopApp
Write-Host 'PASS: Point Cloud Display sets the look and clips a cloud by a box, planes and a sketch plane'
