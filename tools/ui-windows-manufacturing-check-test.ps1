# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ManufacturingCheckCommand.cpp app/commands/ManufacturingCheckView.cpp app/MainWindowManufacturingCheck.cpp
# check-all sources: core/model-api/src/manufacturing_check.rs tools/ui-scripts/manufacturing-check.mitcad-ui tools/ui-scripts/manufacturing-check.json
# Manufacturing Check (mitcad#7292) in the build VM, as
# tools/ui-manufacturing-check-test.sh on Linux: the shared steps
# tools/ui-scripts/manufacturing-check.mitcad-ui on the three components
# mitcad-cli makes in the work folder
# (tools/ui-scripts/manufacturing-check.json). A finding pointed at and
# clicked, a method chosen in the panel and seen in the Bill of Materials, a
# limit changed and brought back, an edit that cures the finding, and the
# check kept and opened again.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-manufacturing-check-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-manufacturing-check'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'manufacturing-check.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/manufacturing-check.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the three components were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/manufacturing-check.mitcad-ui'
Ui-StartApp 'manufacturing-check' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'manufacturing-check: driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "manufacturing-check: driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Manufacturing method of Block chosen: Milling' 'a method chosen in the panel'
Ui-ExpectLog 'Kept Manufacturing Check as Manufacturing1' 'the check kept'
Ui-ExpectLog 'TestDriver: done' 'manufacturing-check: the shared steps'
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"type": "manufacturing"') -or -not $saved.Contains('"name": "Manufacturing1"')) {
  Ui-Fail 'no manufacturing check in the saved file'
}
Write-Host 'ok   the check is in the saved file'
Ui-StopApp
Write-Host 'PASS: components are checked by their methods; a finding is shown, a method and a limit are changed, an edit cures a finding, and the check is kept'
