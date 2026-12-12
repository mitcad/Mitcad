# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchTool.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dController.hpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/construction-cursor.mitcad-ui tools/ui-scripts/construction-cursor.json tools/cli
# Construction (X) at the sketch cursor (mitcad#3652, GitHub
# mitcad/Mitcad#1252) in the build VM, as tools/ui-construction-cursor-test.sh
# on Linux: the shared steps tools/ui-scripts/construction-cursor.mitcad-ui
# on tools/ui-scripts/construction-cursor.json, in the Floating and the
# Docked layout: the construction badge (beside the arrow, Sketch
# precision cross being off by default since mitcad#4442) at tool entry
# and toggled mid-tool, none for Point or after the tool, the 3D sketch's
# Line, arc and spline through the 3D Sketch Palette's box.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-construction-cursor-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-construction-cursor'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'cursor.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/construction-cursor.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/construction-cursor.mitcad-ui'

# The shared script in one layout, on a copy of the design of its own.
function Run-Layout([string]$Layout) {
  $copy = Join-Path $work "cursor-$Layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "construction-cursor-$Layout" @('--ui=qt', '--no-mcp', "--chrome=$Layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "construction cursor driver timed out ($Layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "construction cursor driver failed ($Layout, exit code $exitCode)"
  }
  # Sketch precision cross off by default (mitcad#4442): the arrow, the
  # badges beside it.
  $badges = @(Ui-LogLines | Where-Object { $_ -eq 'Sketch cursor: arrow, icon line, construction' })
  if ($badges.Count -eq 0) { Ui-Fail "no construction badge beside Line's arrow ($Layout)" }
  Ui-ExpectLog 'TestDriver: done' "the badge follows Construction (X) ($Layout)"
  Ui-StopApp
}

Run-Layout 'floating'
Run-Layout 'docked'
Write-Host 'PASS: Construction (X) at the sketch cursor'
