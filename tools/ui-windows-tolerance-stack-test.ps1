# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ToleranceStack.cpp app/commands/ToleranceStackResult.cpp app/commands/InspectCommands.cpp
# check-all sources: app/build/ListTables.cpp app/browser tools/ui-scripts/tolerance-stack.mitcad-ui
# Tolerance Stack (mitcad#7237) in the build VM, as
# tools/ui-tolerance-stack-test.sh on Linux: the shared steps
# tools/ui-scripts/tolerance-stack.mitcad-ui on the shaft and housing
# mitcad-cli makes in the work folder (tools/ui-scripts/tolerance-stack.json):
# the gap picked, five dimensions, the gap by each method, the table as CSV
# and printed; kept, duplicated and saved (checked in the file here).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-tolerance-stack-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-tolerance-stack'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'tolerance-stack.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/tolerance-stack.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the shaft and housing were not made: $($output -join ' / ')" }
# An earlier run's CSV moved away: over a file that exists the save dialog asks.
$csv = Join-Path $work 'tolerance-stack.csv'
if (Test-Path $csv) { Move-Item -Force $csv (Join-Path $work 'tolerance-stack.earlier.csv') }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/tolerance-stack.mitcad-ui'
Ui-StartApp 'tolerance-stack' @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'tolerance stack driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "tolerance stack driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'nominal 0.3; model 0.3 adds up; worst case -0.1 to 0.7 fails, under 0.15, over 0.1' 'the worst case'
Ui-ExpectLog 'Tolerance stack saved as CSV: tolerance-stack.csv' 'the table saved as CSV'
Ui-ExpectLog 'Printed tolerance stack: ' 'the table printed'
Ui-ExpectLog 'Kept Tolerance Stack as ToleranceStack1' 'kept in the document'
Ui-ExpectLog 'TestDriver: done' 'Tolerance Stack through the UI'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "tolerance_stack"') -or -not $saved.Contains('"name": "ToleranceStack1 (2)"')) {
  Ui-Fail 'no ToleranceStack1 with its copy in the saved file'
}
Write-Host 'ok   the stack and its copy are in the saved file'
Ui-StopApp
Write-Host 'PASS: a tolerance stack is calculated, listed, kept, duplicated and saved'
