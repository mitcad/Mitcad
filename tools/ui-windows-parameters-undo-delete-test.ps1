# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/DocumentHost.hpp app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-undo-delete.mitcad-ui tools/ui-scripts/parameters-undo-delete.json
# Undo, Redo and Delete in Edit Parameters (mitcad#3177, GitHub
# mitcad/Mitcad#1106 and #1107) in the build VM, as
# tools/ui-parameters-undo-delete-test.sh on Linux: the shared steps
# tools/ui-scripts/parameters-undo-delete.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/parameters-undo-delete.json): a
# committed expression undone with Ctrl+Z and redone with Ctrl+Y from the
# table, Ctrl+Z in a cell's editor undoing only the typing, an unused
# parameter deleted from its row's context menu and with the Delete key
# (each brought back by one Undo), and a used parameter's Delete refused
# with the delete button's reason.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-parameters-undo-delete-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-parameters-undo-delete'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'parameters-undo-delete.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/parameters-undo-delete.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/parameters-undo-delete.mitcad-ui'
Ui-StartApp 'parameters-undo-delete' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the parameters undo and delete driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the parameters undo and delete driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Parameters window: Undo by its key' 'Undo reaches the design from the table'
Ui-ExpectLog 'Parameters window: Redo by its key' 'Redo reaches the design from the table'
Ui-ExpectLog 'Deleted user parameter spare by the context menu' 'an unused parameter deleted by its row''s menu'
Ui-ExpectLog 'Deleted user parameter spare by the Delete key' 'an unused parameter deleted by the Delete key'
Ui-ExpectLog 'Parameters Delete key refused for used: ' 'a used parameter''s Delete key refused'
Ui-ExpectLog 'TestDriver: done' 'Undo, Redo and Delete in Edit Parameters'
Ui-StopApp
Write-Host 'PASS: Parameters window: Undo, Redo and Delete'
