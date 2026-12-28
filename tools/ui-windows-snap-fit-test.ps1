# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PlasticCommands.cpp app/commands/SnapFitInputs.cpp app/commands/SnapFitFigure.cpp
# check-all sources: core/model/src/features/plastic.rs core/model/src/features/plastic/foot.rs tools/cli
# check-all sources: tools/ui-scripts/snap-fit.mitcad-ui tools/ui-scripts/snap-fit.json
# Plastic Feature's Snap Fit (mitcad#6982), the steps of
# tools/ui-snap-fit-test.sh (tools/ui-scripts/snap-fit.mitcad-ui on the
# design tools/ui-scripts/snap-fit.json makes) in the Floating and the
# Docked layout: a catch square to a wall at 30 degrees, Flip and Other
# Side, the point dragged, picked and typed, three snap fits in one undo
# step with their windows in a mating body.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-snap-fit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'snap-fit.mitcad'
  $output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/snap-fit.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made ($chrome): $($output -join ' / ')" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/snap-fit.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "snap-fit-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the snap fit driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the snap fit driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Snap Fit catch toward face F1:side2' "square to the wall beside the click ($chrome)"
  Ui-ExpectLog 'Snap Fit point 1 dragged to ' "the handle moves the point ($chrome)"
  Ui-ExpectLog 'Added plastic feature (Snap Fit)' "snap fits added ($chrome)"
  Ui-ExpectLog 'TestDriver: quit' "the placements, the points and the windows ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Snap Fit'
