# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/JogFigure.cpp app/framework/NoteFigure.cpp
# check-all sources: core/model/src/features/sheet_jog.rs core/model/src/sheet/folded/jog.rs core/model/src/sheet/folded/bends.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-jog.mitcad-ui tools/ui-scripts/sheet-jog.json
# Jog, a step in a sheet (mitcad#7240), the steps of
# tools/ui-sheet-jog-test.sh (tools/ui-scripts/sheet-jog.mitcad-ui on the
# design tools/ui-scripts/sheet-jog.json makes) in the Floating and the
# Docked layout: a face and a
# line on it picked, the step previewed with its Offset and Angle as
# dimensions in the view; the figure that follows Measured, in light and
# dark; an Offset too small for the bends refused with a button that sets
# the least that fits; the Offset's arrow dragged; OK, and an edit from the
# timeline.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-sheet-jog'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'sheet-jog.mitcad'
  $output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/sheet-jog.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made ($chrome): $($output -join ' / ')" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/sheet-jog.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "sheet-jog-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "the jog driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the jog driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Jog: the least offset 8 mm taken' "the least offset offered and taken ($chrome)"
  Ui-ExpectLog 'Added jog, offset 10 mm (outside)' "a step from its face and line to OK ($chrome)"
  Ui-ExpectLog 'Edited F5' "the step edited from the timeline ($chrome)"
  Ui-ExpectLog 'TestDriver: quit' "the figure, the handle and the volumes ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Sheet jog'
