# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-missing-balloons.mitcad-ui tools/ui-scripts/drawing-missing-balloons.json
# A Bill of Materials' missing balloons (mitcad#3646, GitHub
# mitcad/Mitcad#1240) in the build VM, as
# tools/ui-drawing-missing-balloons-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-missing-balloons.mitcad-ui on a list placed with
# its balloons and a component added since
# (tools/ui-scripts/drawing-missing-balloons.json), in the Floating and the
# Docked layout. The list's Add Missing Balloons puts one balloon on the row
# without one in one undo step; a second time it adds none.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-missing-balloons-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-missing-balloons'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'balloons.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-missing-balloons.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-missing-balloons.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  $copy = Join-Path $work "balloons-$Layout.mitcad"
  Copy-Item $design $copy -Force
  Ui-StartApp "drawing-missing-balloons-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "missing balloons driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "missing balloons driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Context menu: Save Format to Template | Apply Template Format (disabled) | Add Missing Balloons | Hide | Delete' "the list's menu ($Layout)"
  Ui-ExpectLog 'Drawing missing balloons of 1: added 4; unfilled none' "one balloon for the row without one ($Layout)"
  Ui-ExpectLog 'Drawing missing balloons of 1: added none; unfilled none' "none a second time ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "the script ran to its end ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: a Bill of Materials adds its missing balloons'
