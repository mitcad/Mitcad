# SPDX-License-Identifier: MIT
# check-all sources: app/files core/pcb core/model/src/document/board_design.rs core/model/src/document/board_link.rs
# check-all sources: core/model-api/src/boards.rs tools/ui-scripts/board-import.mitcad-ui
# Circuit boards from .kicad_pcb files (mitcad#2648) in the build VM, as
# tools/ui-board-import-test.sh on Linux: the shared input script
# tools/ui-scripts/board-import.mitcad-ui on the reader's sample board
# (written for the tests): File > Import of it into a new design asks
# Insert Board, whose defaults link the board with its three parts, boxes
# standing for their models; Board Options... on its Browser row reads it
# again with its silkscreen (mitcad#2847); undo takes both back.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-board-import-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-board-import'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$sample = Join-Path $PSScriptRoot '..\core\pcb\testdata\sample.kicad_pcb'
Copy-Item $sample (Join-Path $work 'sample.kicad_pcb')
if (-not (Test-Path (Join-Path $work 'sample.kicad_pcb'))) { Ui-Fail 'the sample board' }

# The script types the path with forward slashes, as the log shows them.
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/board-import.mitcad-ui'
Ui-StartApp 'board-import' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Insert Board driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Insert Board driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'File > Import of a .kicad_pcb board: Insert Board links it with its parts'
Ui-StopApp
Write-Host 'PASS: Insert Board'
