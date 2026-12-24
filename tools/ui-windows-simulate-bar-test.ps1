# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/framework/SelectionCreate.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-bar.mitcad-ui tools/ui-scripts/simulate.json
# The Simulate bar and card per study type (mitcad#5947) in the build VM:
# the shared steps tools/ui-scripts/simulate-bar.mitcad-ui (also run by
# tools/ui-simulate-bar-test.sh on Linux and
# tools/ui-macos-simulate-bar-test.sh) in the Floating and the Docked
# layout on the design mitcad-cli makes (tools/ui-scripts/simulate.json):
# the buttons per tab, no menu arrow under a group of one command, disabled
# buttons and their tooltips, New Study's name and no Type choice, the
# card's "Add to study" row, a Browser edit showing the study's tab. The
# 1024 px fit is the Linux test's: session 0's 1024 x 768 desktop keeps the
# window narrower than that. The groups that do not fit collapse here, Solve
# never (mitcad#6479).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-bar-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-bar'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-bar.mitcad-ui'
foreach ($chrome in 'floating', 'docked') {
  $env:MITCAD_TEST_LAYOUT = $chrome
  $design = Join-Path $work "simulate-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "simulate-bar-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$chrome`: the Simulate bar driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$chrome`: the Simulate bar driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$chrome`: the bar per tab, the disabled buttons' reasons, New Study's name, the card's Add to study row, a Browser edit on its tab"
  $left = Get-Content -LiteralPath $script:UiLog | Where-Object { $_ -match '^Ribbon (collapsed|more) SIMULATE_[A-Z_]+: (.*, )?SOLVE(,|$)' } | Select-Object -First 1
  if ($left) { Ui-Fail "$chrome`: Solve left the toolbar ('$left')" }
  Write-Host "ok   $chrome`: Solve never collapsed"
  Ui-StopApp
}
Write-Host "PASS: the Simulate bar and card per study type in both layouts"
