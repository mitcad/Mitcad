# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/sketch/SketchSymbols.cpp app/sketch/SketchController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/sketch/src/symbol_blocks.rs core/model/src/symbol_library.rs
# check-all sources: core/model-commands/src/document/symbols.rs core/model-api/src/symbols.rs
# check-all sources: tools/ui-scripts/symbols-sketch.mitcad-ui tools/ui-scripts/symbols-sketch.json
# The Symbol Library in a sketch (mitcad#6225) in the build VM, as
# tools/ui-symbols-sketch-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-sketch.mitcad-ui on the design mitcad-cli makes,
# in the Floating and the Docked layout, each with an empty My Library:
# Export as Symbol into My Library and This Design, Add
# Symbol's card, the quick search by its key, a library's symbol replaced and
# the placed ones updated from the right-click menu, and the Symbol Library
# window (rename, group, copy, delete, one file out and in).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-symbols-sketch-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-symbols-sketch'),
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
  $design = Join-Path $work 'slots.mitcad'
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/symbols-sketch.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "the design ($chrome)" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/symbols-sketch.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "symbols-sketch-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "the driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Export as Symbol saved: Angle in my' "Export as Symbol saved the outline in My Library ($chrome)"
  Ui-ExpectLog 'Placed symbol my:' "the symbol of My Library placed in the sketch ($chrome)"
  Ui-ExpectLog 'Placed symbol mitcad:el-lamp in Sketch1' "the quick search placed the lamp ($chrome)"
  Ui-ExpectLog 'Update from Library in Sketch1: updated' "Update from Library changed the placed ones ($chrome)"
  Ui-ExpectLog 'Symbol Library import: done' "the library written as a file and read back ($chrome)"
  Ui-ExpectLog 'TestDriver: done' "every step passed ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Symbol Library in a sketch'
