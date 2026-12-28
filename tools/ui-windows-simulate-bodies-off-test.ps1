# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_bodies_off.rs
# check-all sources: tools/ui-scripts/simulate-bodies-off.mitcad-ui tools/ui-scripts/simulate-bodies-off.json
# A body taken off a study in Edit Study (mitcad#7014) in the build VM, as
# tools/ui-simulate-bodies-off-test.sh does on Linux and
# tools/ui-macos-simulate-bodies-off-test.sh on macOS: the shared steps
# tools/ui-scripts/simulate-bodies-off.mitcad-ui in the Floating and the Docked
# layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-bodies-off.json):
# a body with a study material and a mesh size of its own is taken off a static
# study in Edit Study: the panel says that they go, OK takes them off with it
# and one Undo brings the body and both back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-bodies-off-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-bodies-off'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-bodies-off.mitcad-ui'
$made = Join-Path $work 'bodies-off.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-bodies-off.json') --save $made
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
foreach ($chrome in @('floating', 'docked')) {
  $design = Join-Path $work "bodies-off-$chrome.mitcad"
  Copy-Item -LiteralPath $made -Destination $design -Force
  Ui-StartApp "simulate-bodies-off-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "${chrome}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${chrome}: a body leaves its study with its own settings, the panel says which, and Undo brings them back"
  Ui-StopApp
}
Write-Host 'PASS: a body taken off a study'
