# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchAirfoilCommands.cpp app/commands/AirfoilInputs.cpp app/sketch app/MainWindow.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp core/sketch core/model-api/src/sketch_airfoils.rs
# check-all sources: core/model-api/src/airfoil_profile.rs tools/cli tools/ui-scripts/sketch-airfoil.mitcad-ui tools/ui-scripts/sketch-airfoil.json
# Airfoil and Edit Airfoil (mitcad#6184) on Windows, the shared input script
# tools/ui-scripts/sketch-airfoil.mitcad-ui as tools/ui-sketch-airfoil-test.sh
# runs it on Linux, in the Floating and the Docked layout: a NACA 2412 of
# named values previewed, cancelled without a trace, made, undone and
# redone, a parameter outside the sketch and the profile following its
# chord, then edited by a double-click, cancelled and given another
# thickness and a sharp trailing edge.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-airfoil'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-airfoil.mitcad-ui')

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'airfoil.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-airfoil.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the sketch airfoil fixture ($chrome)" }
  $workflow = Join-Path $work 'workflow.mitcad-ui'
  Set-Content -Encoding ascii $workflow ($source.Replace("`nENTER_SKETCH", "`ndblclick-logged '^Timeline Sketch1 at '"))
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = $workflow
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "sketch-airfoil-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "the sketch airfoil driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the sketch airfoil driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "an airfoil made of named values, followed, reopened and edited ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: sketch Airfoil and Edit Airfoil'
