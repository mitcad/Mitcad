# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FlattenCommands.cpp app/framework/Command.cpp app/framework/TestDriver.cpp tools/cli
# Flatten (mitcad#6260, Surface > Modify) in the build VM, as
# tools/ui-flatten-test.sh on Linux: the shared steps
# tools/ui-scripts/flatten.mitcad-ui (a whole cone laid flat through a place
# on its base edge, on the XY plane, saved) and flatten-reopen.mitcad-ui
# (opened again, edited back in place, saved again) on the design that
# mitcad-cli makes (tools/ui-scripts/flatten.json), each saved design checked
# with flatten-check.json.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-flatten-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-flatten'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'flatten.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/flatten.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($name in @('flatten', 'flatten-reopen')) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${name}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  Ui-StopApp
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/flatten-check.json') --open $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${name}: the saved design does not rebuild" }
}
Write-Host 'PASS: Flatten of a whole cone through its base edge, saved, opened again and edited'
