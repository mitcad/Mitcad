# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-shows-columns.mitcad-ui tools/ui-scripts/drawing-shows-columns.json
# A base view's Shows list with its Hidden and Tangent columns at the
# drawing panel's narrowest (mitcad#5377) in the build VM, as
# tools/ui-drawing-shows-columns-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-shows-columns.mitcad-ui on two blocks with long
# names (tools/ui-scripts/drawing-shows-columns.json), in the Floating and
# the Docked layout. The panel widened for the names while the list is
# open, every name whole, the boxes at the right of every row; one body's
# Hidden box draws its hidden lines alone, Use View Style takes the choice
# away; the keys reach and toggle every box of a row.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-shows-columns-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-shows-columns'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'blocks.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-shows-columns.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-shows-columns.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  Ui-StartApp "drawing-shows-columns-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "Shows columns driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "Shows columns driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog ' for the Shows names (chosen 230)' "the panel widened for the Shows names at its narrowest ($Layout)"
  Ui-ExpectLog 'Drawing view 1 Shows current cell Mounting Plate Left: Tangent' "the keys reached a row's Tangent box ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "names whole, boxes at the right, every box by the keys ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: the Shows list keeps whole names beside its Hidden and Tangent boxes, every box by the keys'
