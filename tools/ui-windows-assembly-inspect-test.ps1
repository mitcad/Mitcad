# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/RibbonFit.cpp app/framework/CommandLayout.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/assembly-inspect.mitcad-ui tools/ui-scripts/assembly-inspect.json
# The Assembly tab's Inspect group (mitcad#7585) in the build VM, as
# tools/ui-assembly-inspect-test.sh on Linux: the shared steps
# tools/ui-scripts/assembly-inspect.mitcad-ui on the block and the plate
# mitcad-cli makes in the work folder (tools/ui-scripts/assembly-inspect.json),
# in the Floating and the Docked layout.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-assembly-inspect-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-assembly-inspect'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'assembly-inspect.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/assembly-inspect.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the block on the plate was not made: $($output -join ' / ')" }
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/assembly-inspect.mitcad-ui'
foreach ($layout in @('floating', 'docked')) {
  Ui-StartApp "assembly-inspect-$layout" @('--ui=qt', '--no-mcp', "--chrome=$layout", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "the driver timed out ($layout)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed ($layout, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the Assembly tab's Inspect group ($layout)"
  Ui-StopApp
}
Write-Host 'PASS: the Assembly tab with its Inspect group in a 1024 px wide window, its commands from the buttons and the menu, moved, hidden and brought back'
