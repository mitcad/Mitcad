# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PrintRegionsCommands.cpp core/model/src/features/print_regions.rs
# check-all sources: core/model-leaves/src/mesh_tools/print_regions.rs core/model/src/document/print_region_looks.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/print-regions-panel.mitcad-ui tools/ui-scripts/print-regions-panel.json
# The Print Regions panel (mitcad#4002, follow-up of mitcad#3837) in the
# build VM, as tools/ui-print-regions-panel-test.sh on Linux: the shared
# steps tools/ui-scripts/print-regions-panel.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/print-regions-panel.json, run in the
# work folder, where it writes its STL file), in the Floating and then the
# Docked layout: Cancel writes nothing; a height band split into three
# closed pieces; three regions painted by an angle growth, a kept height
# band, lassos and brush clicks added and taken out, the third merged into
# the second, and OK's feature read back with the regions' colors and picks.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-print-regions-panel-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-print-regions-panel'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/print-regions-panel.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  Write-Host "--- $layout"
  # A new copy of the design in a folder of its own for each layout.
  $work = Join-Path $script:UiOut "files-$layout"
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'print-regions.mitcad'
  Push-Location $work
  try {
    & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/print-regions-panel.json') --save $design
    $made = $LASTEXITCODE
  } finally {
    Pop-Location
  }
  if ($made -ne 0) { Ui-Fail "${layout}: the design was not made" }
  $env:MITCAD_TEST_WORK = $work
  Ui-StartApp "print-regions-panel-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail "${layout}: the Print Regions driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${layout}: the Print Regions driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Command Print Regions cancelled' "${layout}: Cancel closed the panel"
  Ui-ExpectLog 'Added print regions of F2.b0: 1 regions, split' "${layout}: a height band split into pieces"
  Ui-ExpectLog 'Print Regions: merged into region 2' "${layout}: the third region merged into the second"
  Ui-ExpectLog 'Added print regions of F2.b0: 2 regions' "${layout}: the regions' colors committed"
  Ui-ExpectLog 'TestDriver: done' "${layout}: each pick, the merge, the split and Cancel as the panel says"
  Ui-StopApp
}
Write-Host 'PASS: the Print Regions panel paints, merges, splits and cancels'
