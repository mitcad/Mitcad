# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/annotation.rs core/drafting/src/annotation core/drafting/src/render.rs core/drafting/src/command
# check-all sources: core/model-api/src/drafting_annotation.rs
# check-all sources: tools/ui-scripts/drafting-annotation-scaling.mitcad-ui tools/ui-scripts/drafting-annotation-scaling.json tools/ui-scripts/drafting-annotation-scaling.groups
# Annotation scaling of 2D drafting (mitcad#4901) in the build VM: the
# steps tools/ui-scripts/drafting-annotation-scaling.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-annotation-scaling.json)
# and the DXF file written here from drafting-annotation-scaling.groups: an
# annotative text at 2.5 on the paper in viewports at 1:50 and 1:5,
# Annotation Scale typed in the model space, Scale List adding 1:25.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-annotation-scaling-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-annotation-scaling'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-annotation-scaling.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The DXF file: the groups' lines without comments, a group part a line.
$groups = [IO.File]::ReadAllLines((Join-Path $PSScriptRoot 'ui-scripts/drafting-annotation-scaling.groups'))
$lines = $groups | Where-Object { -not $_.StartsWith('#') }
$notes = Join-Path $work 'notes.dxf'
[IO.File]::WriteAllText($notes, ((($lines -join "`n") -replace '\|', "`n") + "`n"))
# In the model's JSON command: forward slashes.
$env:MITCAD_DRAFTING_DXF = $notes.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-annotation-scaling.mitcad-ui'
Ui-StartApp 'drafting-annotation-scaling' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting annotation scaling driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting annotation scaling driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing sheet drafting: ' 'the sheet drew its two viewports'
Ui-ExpectLog '"command":"cannoscale"' 'Annotation Scale was typed in the model space'
Ui-ExpectLog '"command":"scalelistedit"' 'Scale List was typed'
Ui-ExpectLog 'TestDriver: done' 'the viewports showed their scales, the current scale and the list changed'
Ui-StopApp
Write-Host 'PASS: drafting annotation scaling'
