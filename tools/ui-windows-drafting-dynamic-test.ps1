# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dynamic.rs core/model-api/src/drafting_xref.rs core/drafting/src/dynamic core/drafting/src/command/dynamic_cmd.rs
# check-all sources: tools/ui-scripts/drafting-dynamic.mitcad-ui tools/ui-scripts/drafting-dynamic-door.dxf tools/ui-scripts/drafting-dxf-export.json
# 2D drafting dynamic block values (mitcad#5191) in the build VM: the steps
# tools/ui-scripts/drafting-dynamic.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dxf-export.json) and the door of
# tools/ui-scripts/drafting-dynamic-door.dxf: Dynamic Value typed on the
# command line makes the door 36 wide, then Visibility State shows it
# closed with the width kept.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-dynamic-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-dynamic'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue  # files left by an earlier run
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-dxf-export.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$door = Join-Path $work 'door.dxf'
Copy-Item (Join-Path $PSScriptRoot 'ui-scripts/drafting-dynamic-door.dxf') $door
# In the model's JSON command: forward slashes.
$env:MITCAD_DRAFTING_DXF = $door.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-dynamic.mitcad-ui'
Ui-StartApp 'drafting-dynamic' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'drafting dynamic driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting dynamic driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D2 Door' 'the door read from the DXF file opened'
Ui-ExpectLog 'Dynamic Value in the model space of Door' 'the door made 36 wide'
Ui-ExpectLog 'Visibility State in the model space of Door' 'the door shown closed'
Ui-ExpectLog 'TestDriver: done' 'the width kept'
Ui-StopApp
Write-Host 'PASS: drafting dynamic block values'
