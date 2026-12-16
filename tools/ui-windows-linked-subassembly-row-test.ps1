# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/library/EditOptionsPanel.cpp
# check-all sources: app/commands/EditOptionsCommand.cpp app/MainWindowComponentOptions.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/TestDriverModel.cpp
# check-all sources: tools/ui-scripts/linked-subassembly-row.mitcad-ui
# A design linked with its components in a configuration row (mitcad#2695)
# in the build VM, as tools/ui-linked-subassembly-row-test.sh on Linux: the
# shared steps tools/ui-scripts/linked-subassembly-row.mitcad-ui on the
# designs mitcad-cli makes in the work folder
# (tools/ui-scripts/linked-subassembly-row-source.json, saved as
# frame.mitcad, and linked-subassembly-row-holder.json). Insert Component >
# Linked > Whole design in the row Long links the design with its
# components in that row; Edit Options... from the linked component's
# Browser row changes it to the row Short in one undo step, and Undo takes
# it back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-linked-subassembly-row-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-linked-subassembly-row'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$source = Join-Path $work 'frame.mitcad'
$holder = Join-Path $work 'holder.mitcad'
$output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/linked-subassembly-row-source.json') --save $source 2>&1
$status = $LASTEXITCODE
if ($status -eq 0) {
  $output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/linked-subassembly-row-holder.json') --save $holder 2>&1
  $status = $LASTEXITCODE
}
if ($status -ne 0) { Ui-Fail "mitcad-cli: the designs were not made: $($output -join ' / ')" }
# The script with the linked design's path (forward slashes, as Qt's file
# dialog takes them too).
$driverScript = Join-Path $work 'linked-subassembly-row.mitcad-ui'
$steps = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/linked-subassembly-row.mitcad-ui')
Set-Content -Encoding ascii $driverScript ($steps.Replace('@SOURCE@', ($source -replace '\\', '/')))
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = $driverScript
Ui-StartApp 'linked-subassembly-row' @('--ui=qt', '--no-mcp', '--open', $holder)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'linked subassembly row driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "linked subassembly row driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Insert Component row: Long' 'Linked > Whole design in the row Long chosen'
Ui-ExpectLog 'Edit Options of frame: row Short' 'Edit Options... changed the row to Short'
Ui-ExpectLog 'TestDriver: done' 'a design linked with its components in a configuration row'
Ui-StopApp
Write-Host 'PASS: a design is linked with its components in a configuration row and changes its row'
