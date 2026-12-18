# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSelectionStep.cpp app/framework/SelectionStep.hpp app/OcctViewer.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSelection.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-step.mitcad-ui tools/ui-scripts/selection-step.json
# Select Parent and Select Child (mitcad#5212) in the build VM, as
# tools/ui-selection-step-test.sh on Linux: the shared steps
# tools/ui-scripts/selection-step.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/selection-step.json): an edge stepped up by
# Ctrl+Shift+wheel to the top and back down, a root body's face through the
# command search, a face of a component placed twice through the selection
# card's arrows, and the wheel without the keys or in a command's panel
# stepping nothing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-selection-step-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-selection-step'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'selection-step.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/selection-step.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/selection-step.mitcad-ui'
Ui-StartApp 'selection-step' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail 'selection step driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "selection step driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Select Parent: 1 component to 1 component' 'the nested occurrence stepped up to the top-level one'
Ui-ExpectLog 'Select Child: 1 body to 1 edge' 'the wheel walked back down to the edge'
Ui-ExpectLog 'Selection card Select Parent' 'the card arrow stepped up'
Ui-ExpectLog 'TestDriver: done' 'edges, faces, bodies and occurrences stepped up and down'
Ui-StopApp
Write-Host 'PASS: selection step'
