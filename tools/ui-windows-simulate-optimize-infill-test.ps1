# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/commands/InfillZonesCommands.cpp app/browser/BrowserPanel.cpp app/resources/layout/default.json
# check-all sources: core/fea/src/topology/infill.rs core/3mf core/model/src/simulation core/model/src/document/infill_zones.rs
# check-all sources: core/model/src/features/infill_zones.rs core/model/src/print_files/infill_zones.rs core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-optimize-infill.mitcad-ui tools/ui-scripts/simulate-optimize-infill.json
# Optimize Infill in the Simulate workspace (mitcad#6068) in the build VM,
# as tools/ui-simulate-optimize-infill-test.sh on Linux: the shared steps
# tools/ui-scripts/simulate-optimize-infill.mitcad-ui in the Floating and
# the Docked layout on the design that mitcad-cli makes
# (tools/ui-scripts/simulate-optimize-infill.json): Optimize Infill set up
# and solved, the zones in Results, Use in Print Settings, the Infill Zones
# row and its panel, and a 3MF for PrusaSlicer with the zones as modifier
# volumes.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-optimize-infill-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-optimize-infill'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Add-Type -AssemblyName System.IO.Compression.FileSystem
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty: the 3MF of an earlier run would make the export ask to replace it.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-optimize-infill.mitcad-ui'
foreach ($chrome in @('floating', 'docked')) {
  $env:MITCAD_TEST_LAYOUT = $chrome
  # Each layout solves: the other's results of the same study not found
  # (inside the cache folder that Ui-Init empties).
  $script:UiSimulationCache = Join-Path (Join-Path $script:UiOut 'simulation-cache') $chrome
  $design = Join-Path $work "simulate-optimize-infill-$chrome.mitcad"
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-optimize-infill.json') --save $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${chrome}: the design was not made" }
  Ui-StartApp "simulate-optimize-infill-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(400000)) { Ui-Fail "${chrome}: the Optimize Infill driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${chrome}: the Optimize Infill driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Simulation solved PrintStrength1: 1 load case(s), solved' "${chrome}: the infill optimized"
  Ui-ExpectLog 'Simulation infill used: PrintStrength1: InfillZones1 on F1.b0' "${chrome}: Use in Print Settings made the zones"
  Ui-ExpectLog 'TestDriver: done' "${chrome}: Optimize Infill, the zones in Results, Infill Zones and the 3MF"
  $package = [System.IO.Compression.ZipFile]::OpenRead((Join-Path $work "zones-$chrome.3mf"))
  try {
    $entry = $package.GetEntry('Metadata/Slic3r_PE_model.config')
    if ($null -eq $entry) { Ui-Fail "${chrome}: the 3MF has no PrusaSlicer settings" }
    $reader = New-Object System.IO.StreamReader($entry.Open())
    $settings = $reader.ReadToEnd()
    $reader.Dispose()
  } finally {
    $package.Dispose()
  }
  if ($settings -notmatch 'ParameterModifier') { Ui-Fail "${chrome}: the 3MF has no infill zones" }
  Write-Host "ok   ${chrome}: the 3MF has the zones as modifier volumes"
  Ui-StopApp
}
Write-Host 'PASS: Simulate Optimize Infill'
