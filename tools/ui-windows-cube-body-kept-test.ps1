# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp
# check-all sources: app/view/CubeBodyKeep.cpp app/view/CubeBodyKeep.hpp app/view/CubeBodyChoice.cpp app/view/CubeBodyChoice.hpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/ui-scripts/cube-body-kept.json
# check-all sources: tools/ui-scripts/cube-body-kept.mitcad-ui
# check-all sources: tools/ui-scripts/cube-body-kept-restart.mitcad-ui
# check-all sources: tools/ui-scripts/cube-body-kept-restored.mitcad-ui
# The body in the orientation cube's place in its appearance colours, kept
# for every design and over restarts (mitcad#6379), in the build VM, as
# tools/ui-cube-body-kept-test.sh does on Linux, with the same shared steps:
# three runs of the application with the same settings, the second one Docked.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cube-body-kept-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cube-body-kept'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_ORIENTATION_CUBE = '1'
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$design = Join-Path $work 'cube-body-kept.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cube-body-kept.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }

# Run-Phase <script> <options>: one start of the application on the script.
function Run-Phase([string]$Name, [string[]]$Options) {
  Write-Host "--- $Name"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp') + $Options)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "driver timed out ($Name)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "driver failed (exit code $exitCode, $Name)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps completed"
  if ([regex]::IsMatch("$(Ui-LogText)", '(?m)^TestDriver: FAIL')) { Ui-Fail "${Name}: a driver assertion failed" }
}

Run-Phase 'cube-body-kept' @('--chrome=floating', '--open', $design)
Ui-StopApp
Run-Phase 'cube-body-kept-restart' @('--chrome=docked')
$restored = [regex]::Matches("$(Ui-LogText)", [regex]::Escape('Orientation cube body: none (the cube)')).Count
if ($restored -ne 2) { Ui-Fail "Restore gave the standard cube in $restored windows, not in both" }
Write-Host 'ok   Restore Orientation Cube gave the standard cube in both windows'
Ui-StopApp
Run-Phase 'cube-body-kept-restored' @('--chrome=floating', '--open', $design)
Ui-StopApp
Write-Host 'PASS: the body kept as the orientation cube'
