# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/framework/CommandPanel.cpp
# check-all sources: tools/ui-scripts/simulate-steps-so-far.mitcad-ui tools/ui-scripts/simulate-steps-so-far.json
# A study's eye before its first solve, and a nonlinear study's load steps
# while it is solved (mitcad#6969) in the build VM, as
# tools/ui-simulate-steps-so-far-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-steps-so-far.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/simulate-steps-so-far.json).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-steps-so-far-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-steps-so-far'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'steps-so-far.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-steps-so-far.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-steps-so-far.mitcad-ui'
Ui-StartApp 'simulate-steps-so-far' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'the load steps so far driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the load steps so far driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'a meshed study before and during its solve, the load steps kept so far in the view and in Results, the final results'
Ui-StopApp
Write-Host 'PASS: the load steps of a nonlinear study while it is solved'
