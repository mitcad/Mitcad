# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EmbossCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/emboss-faces.mitcad-ui tools/ui-scripts/emboss-faces.json
# Emboss onto several faces of one body, New Body and New Component
# (mitcad#4694) in the build VM, as tools/ui-emboss-faces-test.sh on Linux,
# in the Floating and the Docked layout: the shared steps
# tools/ui-scripts/emboss-faces.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/emboss-faces.json): a rectangle projected across
# the two side faces of a rod and raised, both faces back in the edits from
# the timeline, New Body and New Component leaving the rod unchanged.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-emboss-faces-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-emboss-faces'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'faces.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/emboss-faces.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/emboss-faces.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  # A copy each: the run leaves the design changed and unsaved.
  $copy = Join-Path $work "faces-$layout.mitcad"
  Copy-Item -Force $design $copy
  Ui-StartApp "emboss-faces-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $copy)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "emboss faces driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "emboss faces driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'Added emboss (Raise) of 1 profile(s) on 2 faces, projected, depth 1' "raised across both faces ($layout)"
  Ui-ExpectLog 'Added emboss (New Body) of 1 profile(s) on 2 faces, projected, depth 1' "New Body across both faces ($layout)"
  Ui-ExpectLog 'Emboss: Raise or Sink = New Component' "New Component chosen in the edit ($layout)"
  Ui-ExpectLog 'TestDriver: done' "both faces back in the edits, the rod unchanged ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: emboss several faces'
