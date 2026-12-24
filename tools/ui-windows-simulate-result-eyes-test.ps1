# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/BrowserEyeSwipe.cpp
# check-all sources: tools/ui-scripts/simulate-result-eyes.mitcad-ui tools/ui-scripts/simulate-result-eyes.json
# The studies' Show eyes and the results that follow the current study
# (mitcad#5924) in the build VM: the shared steps
# tools/ui-scripts/simulate-result-eyes.mitcad-ui (also run by
# tools/ui-simulate-result-eyes-test.sh on Linux and
# tools/ui-macos-simulate-result-eyes-test.sh) in the Floating and the Docked
# layout on the design mitcad-cli makes
# (tools/ui-scripts/simulate-result-eyes.json): a static and a thermal study
# solved, each study's eye showing its results and its tab, one at a time,
# the results following the tabs, Hide Results, an unsolved study's eye.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-result-eyes-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-result-eyes'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start: nothing of an earlier run in the same build folder.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-result-eyes.mitcad-ui'
foreach ($chrome in 'floating', 'docked') {
  $design = Join-Path $work "result-eyes-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-result-eyes.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "simulate-result-eyes-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(420000)) { Ui-Fail "$chrome`: the study eyes driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$chrome`: the study eyes driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$chrome`: two solved studies' eyes, one at a time, the results following the tabs, Hide Results, an unsolved study's eye"
  Ui-StopApp
}
Write-Host "PASS: the studies' Show eyes in both layouts"
