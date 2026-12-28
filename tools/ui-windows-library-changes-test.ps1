# SPDX-License-Identifier: MIT
# check-all sources: app/print app/files/MainWindowPrint.cpp app/framework/TestDriver.cpp core/model/src/document/library_changes.rs core/model/src/document/library_items.rs
# What a design's copy of a library process changes from it (mitcad#7111),
# in the build VM: the same driver script as the Linux test
# (tools/ui-scripts/library-changes.mitcad-ui: the marks, the tabs' numbers
# and the line on top, Changed only, one setting reset, Reset All, undo, the
# * in Send to Slicer's picker) on a design mitcad-cli makes from
# tools/ui-scripts/library-changes.json. The pictures go to the output
# folder.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-library-changes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# The user's library in the test's own folder, empty at the start: the
# design's process comes from it.
$env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $script:UiOut 'print-library'
if (Test-Path $env:MITCAD_PRINT_LIBRARY_DIR) { Remove-Item -Recurse -Force $env:MITCAD_PRINT_LIBRARY_DIR }
$design = Join-Path $script:UiOut 'changes.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/library-changes.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'library changes fixture creation failed' }
$env:MITCAD_TEST_WORK = $script:UiOut
$env:MITCAD_TEST_COLOR_SCHEME = 'light'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/library-changes.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '70'
Ui-StartApp 'changes' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
# The handle read while the app runs: without it ExitCode stays empty after
# the exit (Start-Process -PassThru), which read as a failure on Windows.
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'library changes driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "library changes driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "a copy's changes marked, listed, reset and undone"
Ui-StopApp
Write-Host 'PASS: library changes'
