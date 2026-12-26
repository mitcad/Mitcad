# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/browser/BrowserController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/features/reference_geometry.rs core/model-commands/src/document/reference_links.rs
# check-all sources: tools/ui-scripts/reference-geometry.mitcad-ui tools/ui-scripts/reference-geometry.json
# Reference Geometry and Reference Edges (mitcad#3444, follow-up of
# mitcad#3200) in the build VM, as tools/ui-reference-geometry-test.sh on
# Linux, Floating and Docked: the shared steps
# tools/ui-scripts/reference-geometry.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/reference-geometry.json), two touching
# blocks in two components. Reference Edges and Reference Geometry pick in
# the occurrences and add linked references; the timeline's Detach from
# Source and Link to Source, each one undo step; the edit panel of a
# detached reference links it; a link to a deleted source is refused in
# words.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-reference-geometry-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-reference-geometry'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'reference-geometry.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/reference-geometry.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/reference-geometry.mitcad-ui'

foreach ($layout in @('floating', 'docked')) {
  # A fresh copy of the design for each layout.
  $copy = Join-Path $work "reference-geometry-$layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "reference-geometry-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $copy)
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "Reference Geometry driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "Reference Geometry driver failed (exit code $exitCode, $layout)"
  }
  Ui-ExpectLog 'Added Reference Edges' "OK adds the linked curve ($layout)"
  Ui-ExpectLog 'Added Reference Geometry' "OK adds the linked surface body ($layout)"
  Ui-ExpectLog 'Detach from Source of ReferenceFaces1: done' "the timeline detaches the reference ($layout)"
  Ui-ExpectLog 'Link to Source of ReferenceFaces1: done' "the timeline links it again ($layout)"
  Ui-ExpectLog 'Link to Source of ReferenceEdges1: done' "the same on the edges ($layout)"
  Ui-ExpectLog 'Link to Source of ReferenceFaces1 refused: ' "a link to a deleted source is refused ($layout)"
  Ui-ExpectLog 'TestDriver: done' "Reference Geometry and Reference Edges ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: Reference Geometry and Reference Edges'
