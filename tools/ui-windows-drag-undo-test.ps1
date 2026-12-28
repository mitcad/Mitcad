# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/MainWindow.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/document/pose_history.rs core/model-api/src/assembly_poses.rs tools/cli
# check-all sources: tools/ui-scripts/drag-undo.mitcad-ui tools/ui-scripts/drag-warning.json
# The pointer over components that drag, and Undo and Redo of the drags that
# posed them (mitcad#7378), the steps of tools/ui-drag-warning-test.sh
# (tools/ui-scripts/drag-undo.mitcad-ui on the design
# tools/ui-scripts/drag-warning.json makes) in the Floating and the Docked
# layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drag-undo-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drag-undo'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

$env:MITCAD_LOG_PICKS_ONLY = '^Pick (edge|vertex|face) F[13][.]b0/'
foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'drag-undo.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drag-warning.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design ($chrome)" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drag-undo.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "drag-undo-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "the drag undo driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the drag undo driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the pointer over components, and Undo and Redo of their drags ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: The pointer over components, and Undo and Redo of their drags'
