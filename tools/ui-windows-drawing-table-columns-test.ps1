# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-table-columns.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table's columns (mitcad#4758) in the build VM, as
# tools/ui-drawing-table-columns-test.sh on Linux: the shared steps
# tools/ui-scripts/drawing-table-columns.mitcad-ui on a Bill of Materials
# (tools/ui-scripts/drawing-table-columns.json), in the Floating and the
# Docked layout, the drawing panel at its least width. Column Order's Move
# Up and Move Down, a column's Column Header (with accents), Column Width
# (mm) and Alignment, the table's Row Height (mm) and the drag of the last
# column's border on the sheet, each one undo step, undone and redone.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drawing-table-columns-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drawing-table-columns'),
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
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drawing-table-columns.mitcad-ui'

# The shared script in one layout.
function Run-Layout([string]$Layout) {
  $copy = Join-Path $work "table-$Layout.mitcad"
  Copy-Item $design $copy -Force
  Ui-StartApp "drawing-table-columns-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(200000)) { Ui-Fail "table columns driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "table columns driver failed ($Layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Drawing panel width 230' "the narrow panel ($Layout)"
  Ui-ExpectLog 'Drawing table 1 column quantity selected' "a column selected in Column Order ($Layout)"
  Ui-ExpectLog 'Drawing table 1 column quantity moved to 1' "Move Up ($Layout)"
  Ui-ExpectLog 'Drawing table 1 column quantity moved to 2' "Move Down ($Layout)"
  Ui-ExpectLog ' right 25.0 | name "NAME" ' "the column's header, width and alignment drawn ($Layout)"
  Ui-ExpectLog 'Drawing table 1 column material dragged to ' "the border dragged on the sheet ($Layout)"
  Ui-ExpectLog 'Drawing table 1 title none, its grid from ' "the title cleared, none drawn ($Layout)"
  Ui-ExpectLog 'Drawing table 1 title its own' "the table's own title typed again ($Layout)"
  Ui-ExpectLog 'Drawing table 1 header row bottom' "Header Row Bottom ($Layout)"
  Ui-ExpectLog 'Drawing table 1 header drawn: row bottom, bold+italic+underline; grid from ' "the header at the bottom, bold, italic and underlined ($Layout)"
  Ui-ExpectLog 'TestDriver: done' "the script ran to its end ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: a drawing table sets its columns, their fields and a border drag'
