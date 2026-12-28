# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/MainWindow.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# The Text tool's settings panel (mitcad#6990) on Windows, the shared input
# script tools/ui-scripts/sketch-text-panel.mitcad-ui as
# tools/ui-sketch-text-panel-test.sh runs it on Linux: texts added with the
# panel's settings, cancelled, typed in the view, and in a frame that their
# Angle turns.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sketch-text-panel'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'text.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-panel.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'sketch text panel fixture creation failed' }
$workflow = Join-Path $work 'workflow.mitcad-ui'
$source = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-panel.mitcad-ui')
Set-Content -Encoding ascii $workflow ($source.Replace('ENTER_SKETCH', "dblclick-logged '^Timeline Sketch1 at '"))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = $workflow
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'sketch-text-panel' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'sketch text panel driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sketch text panel driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'texts added with the panel of the Text tool, their frame turned'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-text-panel-check.json') --open $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the saved texts do not have the settings of the panel' }
Ui-StopApp
Write-Host 'PASS: settings panel of the Text tool'
