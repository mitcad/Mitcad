# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp tools/ui-scripts/simulate-workspace.mitcad-ui
# The Simulate workspace (mitcad#5712) in the build VM: the shared steps
# tools/ui-scripts/simulate-workspace.mitcad-ui (also run by
# tools/ui-simulate-workspace-test.sh on Linux and
# tools/ui-macos-simulate-workspace-test.sh) in the Floating and the Docked
# layout on the design mitcad-cli makes (tools/ui-scripts/simulate.json):
# Simulate right after Design in the selector's list, its tabs the study
# types, New Study of the tab's type, a study's Browser row showing its
# type's tab, the glyphs only in the workspace.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-workspace-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-workspace'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-workspace.mitcad-ui'
foreach ($chrome in 'floating', 'docked') {
  $design = Join-Path $work "simulate-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
  Ui-StartApp "simulate-workspace-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$chrome`: the Simulate workspace driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$chrome`: the Simulate workspace driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "$chrome`: a study of each tab's type, the Browser's rows showing their type's tab, the glyphs only in the workspace"
  Ui-StopApp
}
Write-Host "PASS: the Simulate workspace's study types' tabs in both layouts"
