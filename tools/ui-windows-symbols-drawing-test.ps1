# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/drawings/DrawingWorkspaceSymbols.cpp app/drawings/DrawingWorkspaceDraft.cpp
# check-all sources: app/drawings/DraftCommandLine.cpp app/drawings/DrawingWorkspaceSelectDialogs.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/drafting/src/command/symbol_cmd.rs
# check-all sources: core/model/src/symbol_library.rs core/model-api/src/symbols.rs core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/symbols-drawing.mitcad-ui tools/ui-scripts/symbols-drawing.json
# The Symbol Library in a drawing (mitcad#6225) in the build VM, as
# tools/ui-symbols-drawing-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-drawing.mitcad-ui on the design mitcad-cli makes,
# in the Floating and the Docked layout, each with an empty My Library:
# on the Model tab and on a sheet Export as Symbol with
# its base point clicked, Add Symbol's card, the command line's SY with the
# quick search and a tag asked, Update from Library in the right-click menu,
# and the Symbol Library window over the drawing.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-symbols-drawing-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-symbols-drawing'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  # The output folder is the same in every run: the symbols an earlier run
  # saved in My Library would be there, and the script starts from none.
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $work | Out-Null
  $env:MITCAD_PRINT_LIBRARY_DIR = Join-Path $work 'library'
  $design = Join-Path $work 'drawing.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/symbols-drawing.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design ($chrome)" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/symbols-drawing.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "symbols-drawing-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "the driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Export as Symbol saved: Bracket in design' "Export as Symbol saved the selection in This Design ($chrome)"
  Ui-ExpectLog '"undo":"Add Symbol in the model space of Drawing1"' "symbols placed on the Model tab ($chrome)"
  Ui-ExpectLog '"undo":"Add Symbol in the paper space of Sheet1 of Drawing1"' "a symbol placed on the sheet ($chrome)"
  Ui-ExpectLog 'Symbol search chosen: Contactor and Relay Coil' "SY and the quick search ($chrome)"
  Ui-ExpectLog 'Export as Symbol saved: Rule in my' "the sheet's line saved in My Library ($chrome)"
  Ui-ExpectLog 'TestDriver: done' "every step passed ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Symbol Library in a drawing'
