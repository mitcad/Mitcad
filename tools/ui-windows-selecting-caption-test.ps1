# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/framework/CommandSession.cpp
# check-all sources: app/commands/SketchCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/selecting-caption.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# The selection button that takes the picks says Selecting... (mitcad#3541)
# in the build VM, as tools/ui-selecting-caption-test.sh on Linux: the
# shared steps tools/ui-scripts/selecting-caption.mitcad-ui on the design of
# tools/ui-scripts/sketch-blend-curve.json: Blend Curve's Curve 1 and
# Curve 2 after a selection made before the command, after the clear
# button and after a click on the other button, and Circular Pattern's
# Objects (several picks, its count kept) and optional Center Point. Run in
# the Floating layout in the light theme, in the Floating layout in the
# dark theme at a system text size of 175 %, and in the Docked layout in
# the dark theme at 175 %; the panel's inputs whole in each.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-selecting-caption-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-selecting-caption'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'selecting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sketch-blend-curve.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/selecting-caption.mitcad-ui'

foreach ($run in @('floating:light:100', 'floating:dark:175', 'docked:dark:175')) {
  $layout, $scheme, $size = $run -split ':'
  $name = "selecting-caption-$layout-$scheme-$size"
  $env:MITCAD_TEST_LAYOUT = "$layout-$scheme-$size"
  $env:MITCAD_TEST_COLOR_SCHEME = $scheme
  if ($size -eq '100') {
    Remove-Item Env:MITCAD_TEST_SYSTEM_TEXT_SIZE -ErrorAction SilentlyContinue
  } else {
    $env:MITCAD_TEST_SYSTEM_TEXT_SIZE = $size
  }
  Write-Host "--- $layout, $scheme, system text size $size%"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${name}: the selecting caption driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: the selecting caption driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: only the input taking the picks says Selecting..., counts kept"
  Ui-StopApp
}
Remove-Item Env:MITCAD_TEST_LAYOUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_COLOR_SCHEME -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_SYSTEM_TEXT_SIZE -ErrorAction SilentlyContinue
Write-Host 'PASS: the selection button taking the picks says Selecting...'
