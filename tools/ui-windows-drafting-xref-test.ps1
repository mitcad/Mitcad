# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/xref.rs core/drafting/src/command/xref_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references (mitcad#4755) in the build VM: the steps
# tools/ui-scripts/drafting-xref.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-xref.json: Drawing1, empty), saved
# beside a second drawing site.dxf (from tools/ui-scripts/drafting-xref-site.json):
# the drawing attached with XATTACH from the design's folder, reloaded and
# bound with XREF; all typed at the command line.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-xref-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-xref'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-xref.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The second drawing, written as site.dxf beside the design.
$site = Join-Path $work 'site.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-xref-site.json') --save $site
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the second drawing was not made' }
& $Cli convert $site (Join-Path $work 'site.dxf')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the second drawing was not written as DXF' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-xref.mitcad-ui'
Ui-StartApp 'drafting-xref' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'drafting external references driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting external references driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"undo":"Attach External Reference in the model space of Drawing1"' 'the drawing was attached'
Ui-ExpectLog '"undo":"External References in the model space of Drawing1"' 'the reference was reloaded and bound'
Ui-ExpectLog 'TestDriver: done' 'the drawing took the external reference'
Ui-StopApp
Write-Host 'PASS: drafting external references'
