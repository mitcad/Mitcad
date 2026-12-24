# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/sketch/SketchController.cpp app/sketch/Sketch3dController.cpp
# check-all sources: tools/ui-scripts/jointed-component-sketch.mitcad-ui app/framework/TestDriver.cpp
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125, Cloud #2345), in the build VM, as
# tools/ui-jointed-component-sketch-test.sh on Linux: the shared steps
# tools/ui-scripts/jointed-component-sketch.mitcad-ui on the design
# mitcad-cli makes in the work folder
# (tools/ui-scripts/jointed-component-sketch.json). A 2D and a 3D sketch
# are edited where the joint has the component, a dimension's drag moves
# nothing else, and Finish Sketch and Cancel Sketch leave the component
# there.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-jointed-component-sketch-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-jointed-component-sketch'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'axle.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/jointed-component-sketch.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/jointed-component-sketch.mitcad-ui'
Ui-StartApp 'jointed-component-sketch' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'jointed component sketch driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "jointed component sketch driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Edited sketch F2 in the design: curves from (60.000, 10.000, 5.000), dimensions from (60.000, 10.000, 5.000)' 'the sketch edited where the joint has its component'
Ui-ExpectLog 'Edited sketch F3 in the design: curves from (60.000, 10.000, 5.000), dimensions from (60.000, 10.000, 5.000)' 'the 3D sketch edited there too'
Ui-ExpectLog 'TestDriver: done' 'a dimension dragged, the sketches finished and cancelled'
Ui-StopApp
Write-Host 'PASS: a sketch of a component placed by a later joint is edited where the joint has it'
