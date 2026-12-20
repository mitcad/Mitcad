# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-table-split.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table split into blocks side by side (mitcad#5596) in the build
# VM, as tools/ui-drawing-table-split-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-table-split.mitcad-ui on a Bill of Materials of
# two rows (tools/ui-scripts/drawing-table-columns.json), in the Floating
# and the Docked layout, the drawing panel at its least width. Split After
# Rows, Repeat Header, Split Direction and Split Gap (mm), the
# column-border drag in the second block and Split After Rows cleared, each
# one undo step, the panel's other rows as wide throughout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-table-split-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-table-split'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'table.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drawing-table-columns.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-table-split.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  $copy = Join-Path $work "table-$Layout.mitcad"
  Copy-Item $design $copy -Force
  Ui-StartApp "drawing-table-split-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "table split driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "table split driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Drawing panel width 230' "the narrow panel ($Layout)"
  Ui-ExpectLog 'Drawing table 1 split_rows 1' "Split After Rows set ($Layout)"
  Ui-ExpectLog 'Drawing table 1 split into 2 blocks: ' "the sheet draws two blocks ($Layout)"
  Ui-ExpectLog 'Drawing table 1 repeat_header off' "Repeat Header off ($Layout)"
  Ui-ExpectLog 'Drawing table 1 split_side right' "Split Direction Right ($Layout)"
  Ui-ExpectLog 'Drawing table 1 split_gap 5' "Split Gap (mm) set ($Layout)"
  Ui-ExpectLog 'Drawing table 1 column quantity dragged to ' "the border dragged in the second block ($Layout)"
  Ui-ExpectLog 'Drawing table 1 split_rows none' "Split After Rows cleared ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "the script ran to its end ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: a drawing table splits into blocks through its panel'
