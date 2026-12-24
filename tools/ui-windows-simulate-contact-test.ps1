# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea
# The Simulate workspace's contacts that open and slide and bolt preload
# (mitcad#3278) in the build VM, as tools/ui-simulate-contact-test.sh on
# Linux: the shared steps tools/ui-scripts/simulate-contact.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/simulate-contact.json): a
# study of a base plate and a block on it, their contact made a friction
# contact, Fixed, Pressure, a bolt connector preloaded, Study Material,
# Check, Solve (the preload and the load case), Results (the preload's
# contact pressure, kept), the Browser's rows of the bolt and the contact.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-contact-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-contact'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'simulate-contact.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-contact.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-contact.mitcad-ui'
Ui-StartApp 'simulate-contact' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(480000)) { Ui-Fail 'simulate contact driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate contact driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Simulation contact edited in Static1: Contact1 friction' 'the contact made a friction contact'
Ui-ExpectLog 'Simulation bolt added in Static1: Bolt1 connector force' 'a bolt connector preloaded by a force'
Ui-ExpectLog 'Simulation solved Static1: 2 load case(s), solved' 'the preload and the load case solved'
Ui-ExpectLog 'TestDriver: done' 'study, contact, bolt, material, check, solve, results and rows'
Ui-StopApp
Write-Host 'PASS: Simulate contacts and bolt preload'
