# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/ToolTurn.hpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchBlocks.cpp app/MainWindowJobs.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/sketch-tool-release.mitcad-ui tools/ui-scripts/sketch-symmetry-center.json tools/cli
# The button's release and Esc while a sketch tool's own job computes
# (mitcad#6161) in the build VM, as tools/ui-sketch-tool-release-test.sh on
# Linux: the shared steps tools/ui-scripts/sketch-tool-release.mitcad-ui on
# the design that mitcad-cli makes
# (tools/ui-scripts/sketch-symmetry-center.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-tool-release-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-tool-release'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'sketch-tool-release.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-symmetry-center.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_JOB_SLEEP_MS = 'sketch.add_constraint=200,add_sketch_block=1200'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-tool-release.mitcad-ui'
Ui-StartApp 'sketch-tool-release' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'sketch tool release driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch tool release driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Sketch release goes on: the tool' 'the release inside the job ends the tool after it'
Ui-ExpectLog 'Sketch Esc goes on: the tool' 'Esc inside the job ends the tool after it'
Ui-ExpectLog 'Sketch release behind a dialog: taken after the tool' 'the release behind the progress dialog'
Ui-ExpectLog 'TestDriver: done' 'a release or Esc while a sketch tool computes'
Ui-StopApp
Write-Host 'PASS: a release or Esc while a sketch tool computes'
