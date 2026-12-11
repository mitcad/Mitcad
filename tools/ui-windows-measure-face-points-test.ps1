# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/OcctViewer.cpp tools/cli
# Measure's Points on Faces (mitcad#4114): the shared
# tools/ui-scripts/measure-face-points.mitcad-ui, as
# tools/ui-measure-face-points-test.sh runs it on Linux, in the Floating and
# the Docked layout.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-measure-face-points'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'spheres.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/measure-face-points.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'measure face points fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/measure-face-points.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "measure-face-points-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(170000)) { Ui-Fail "measure face points driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "measure face points driver failed in the $layout layout (exit code $exitCode)"
  }
  Ui-ExpectLog 'View hover highlight: hidden' "no face highlight under the pointer with Points on Faces ($layout)"
  Ui-ExpectLog 'TestDriver: done' "two clicked points read their Distance, dx, dy and dz ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: Measure Points on Faces'
