# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dPalette.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/HistoryKeys.cpp app/framework/HistoryKeys.hpp app/framework/KeyPosition.cpp
# check-all sources: app/framework/ShortcutSequenceWait.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-field-undo.mitcad-ui tools/ui-scripts/sketch-field-undo.json
# Undo and Redo by their keys while a drawing tool's value field has the
# keyboard (mitcad#7294) in the build VM, as
# tools/ui-sketch-field-undo-test.sh on Linux: the shared steps
# tools/ui-scripts/sketch-field-undo.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/sketch-field-undo.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-sketch-field-undo-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-field-undo'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'field-undo.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-field-undo.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sketch-field-undo.mitcad-ui'
Ui-StartApp 'sketch-field-undo' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'sketch field undo driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch field undo driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Undo and Redo by their keys over an untouched value field'
Ui-StopApp
Write-Host 'PASS: Undo and Redo by their keys over an untouched value field'
