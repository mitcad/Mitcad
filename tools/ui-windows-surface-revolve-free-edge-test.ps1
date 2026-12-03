# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/Command.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp tools/cli
# Surface Revolve's and Surface Helix's Axis take a straight free edge of a
# surface body (mitcad#2889, a follow-up of mitcad#2820) in the build VM,
# as tools/ui-surface-revolve-free-edge-test.sh on Linux: the shared steps
# tools/ui-scripts/surface-revolve-free-edge.mitcad-ui (the rim's free
# edge taken as the axis of a surface revolve and a surface helix, the
# design saved) and surface-revolve-free-edge-reopen.mitcad-ui (opened
# again, both edited and rebuilt, saved again) on the design that
# mitcad-cli makes (tools/ui-scripts/surface-revolve-free-edge.json), each
# saved design checked with surface-revolve-free-edge-check.json.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-surface-revolve-free-edge-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-surface-revolve-free-edge'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'surface-revolve-free-edge.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/surface-revolve-free-edge.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($name in @('surface-revolve-free-edge', 'surface-revolve-free-edge-reopen')) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$name.mitcad-ui"
  Ui-StartApp $name @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${name}: driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${name}: driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${name}: the shared steps"
  Ui-StopApp
  & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/surface-revolve-free-edge-check.json') --open $design
  if ($LASTEXITCODE -ne 0) { Ui-Fail "${name}: the saved design does not rebuild" }
}
Write-Host 'PASS: Surface Revolve and Surface Helix about a free edge, saved, opened again and edited'
