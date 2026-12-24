# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-study-material.mitcad-ui tools/ui-scripts/simulate-study-material.json
# Study Material's body's own material and a study's override (mitcad#5925)
# in the build VM: the shared steps
# tools/ui-scripts/simulate-study-material.mitcad-ui (also run by
# tools/ui-simulate-study-material-test.sh on Linux and
# tools/ui-macos-simulate-study-material-test.sh) in the Floating and the
# Docked layout on the design mitcad-cli makes
# (tools/ui-scripts/simulate-study-material.json): the body's own by
# default, an override said and marked, the body's own material unchanged,
# the override taken off.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-study-material-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-study-material'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start: nothing of an earlier run in the same build folder.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-study-material.mitcad-ui'
foreach ($chrome in 'floating', 'docked') {
  $design = Join-Path $work "study-material-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-study-material.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "simulate-study-material-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$chrome`: the Study Material driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$chrome`: the Study Material driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$chrome`: the body's own by default, an override said and marked, the body's own material unchanged, the override taken off"
  Ui-StopApp
}
Write-Host "PASS: Study Material's body's own material in both layouts"
