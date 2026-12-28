# SPDX-License-Identifier: MIT
# check-all sources: app/print app/icons app/framework/Icons.cpp app/framework/TestDriver.cpp core/print-keys/src/table.rs
# The print patterns' icons in the settings form (mitcad#7112), in the build
# VM: the same driver script as the Linux test
# (tools/ui-scripts/print-pattern-icons.mitcad-ui) on a design mitcad-cli
# makes from tools/ui-scripts/print-pattern-icons.json.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-print-pattern-icons'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$design = Join-Path $script:UiOut 'patterns.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/print-pattern-icons.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'print pattern icons fixture creation failed' }
# The user's library in the test's own folder: empty.
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $script:UiOut 'print-library'
$env:MITCAD_TEST_WORK = $script:UiOut
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/print-pattern-icons.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '70'
Ui-StartApp 'patterns' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru), which read as a failure on Windows.
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'print pattern icons driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "print pattern icons driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a pattern chosen with its icon, Auto without one, passed'
Ui-StopApp
Write-Host 'PASS: print pattern icons'
