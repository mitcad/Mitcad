# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp app/commands/WeldFigure.cpp app/framework/NoteFigure.cpp
# check-all sources: tools/ui-scripts/weld-figure.mitcad-ui tools/ui-scripts/weld-figure.json
# The Weld panel's figure and sizes (mitcad#6571), the steps of
# tools/ui-weld-figure-test.sh (tools/ui-scripts/weld-figure.mitcad-ui on the
# design tools/ui-scripts/weld-figure.json makes) in the Floating and the
# Docked layout: the figure changes with Type, in light and dark; a fillet
# by z1, z2 and s and a groove by s, Beta1, Beta2, g1 and g2; the beads'
# names in the Browser.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-weld-figure'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}

foreach ($chrome in @('floating', 'docked')) {
  $work = Join-Path $script:UiOut "files-$chrome"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'weld-figure.mitcad'
  $output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/weld-figure.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the design was not made ($chrome): $($output -join ' / ')" }
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/weld-figure.mitcad-ui'
  $env:MITCAD_TEST_STEP_MS = '100'
  Ui-StartApp "weld-figure-$chrome" @('--ui=qt', '--no-mcp', '--no-recovery', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "the weld figure driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the weld figure driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'Panel Weld figure figure: stake: Width, Width' "the figure changes with Type ($chrome)"
  Ui-ExpectLog 'Added weld (Fillet)' "a fillet by z1, z2 and s ($chrome)"
  Ui-ExpectLog 'Edited F5' "a groove by s, Beta1 and Beta2 ($chrome)"
  Ui-ExpectLog 'TestDriver: quit' "the figure, the sizes and the beads' names ($chrome)"
  Ui-StopApp
}
Write-Host 'PASS: Weld figure'
