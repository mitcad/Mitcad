# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/browser/SketchPlace.cpp app/browser/ComponentOrigin.cpp
# check-all sources: tools/ui-scripts/isolated-occurrence-sketch.mitcad-ui app/framework/TestDriver.cpp
# Sketches of a component placed three times, made on an isolated
# occurrence (mitcad#4455, mitcad#4478, Cloud #1731), in the build VM, as
# tools/ui-isolated-occurrence-sketch-test.sh on Linux: the shared steps
# tools/ui-scripts/isolated-occurrence-sketch.mitcad-ui on the design
# mitcad-cli makes in the work folder
# (tools/ui-scripts/isolated-occurrence-sketch.json). Bolt:2 isolated, a
# sketch on its box and one on Bolt's XZ origin plane, which is drawn at
# Bolt:2: both stay drawn there after Finish Sketch, Unisolate, and Save,
# close and Open, and Edit Sketch edits the second there.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-isolated-occurrence-sketch-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-isolated-occurrence-sketch'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'bolts.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/isolated-occurrence-sketch.json') --save $design 2>&1
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made: $($output -join ' / ')" }
# The script opens the saved design again by this path (forward slashes).
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_PICKS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/isolated-occurrence-sketch.mitcad-ui'
Ui-StartApp 'isolated-occurrence-sketch' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'isolated occurrence sketch driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "isolated occurrence sketch driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Sketches placed: F2 at O2' 'the finished sketch drawn on the isolated occurrence'
Ui-ExpectLog "Origin drawn: Bolt's at O2, the root's pale" 'the origin drawn on the isolated occurrence'
Ui-ExpectLog 'Sketch Sketch2 kept at O2' 'the origin-plane sketch kept where it was made'
Ui-ExpectLog 'TestDriver: done' 'the sketches drawn and edited on the isolated occurrence, also after Open'
Ui-StopApp
Write-Host 'PASS: sketches stay on the isolated occurrence they were made on, also after Open'
