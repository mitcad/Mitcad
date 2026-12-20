# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/xref.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-open.mitcad-ui tools/ui-scripts/drafting-xref-site.json
# External references loaded when a DXF file opens (mitcad#5192) in the
# build VM: the steps tools/ui-scripts/drafting-xref-open.mitcad-ui on a
# DXF file written here with two external references: one whose file
# mitcad-cli writes beside it (tools/ui-scripts/drafting-xref-site.json),
# one whose file is not there.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-xref-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-xref-open'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# The referenced drawing, written as site.dxf.
$site = Join-Path $work 'site.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-xref-site.json') --save $site
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the referenced drawing was not made' }
& $Cli convert $site (Join-Path $work 'site.dxf')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the referenced drawing was not written as DXF' }
# The file opened: references of site.dxf and of gone.dxf (not there).
$groups = @('0', 'SECTION', '2', 'HEADER', '9', '$INSUNITS', '70', '4', '0', 'ENDSEC',
  '0', 'SECTION', '2', 'BLOCKS',
  '0', 'BLOCK', '8', '0', '2', 'site', '70', '4', '10', '0', '20', '0', '30', '0', '3', 'site', '1', 'site.dxf',
  '0', 'ENDBLK', '8', '0',
  '0', 'BLOCK', '8', '0', '2', 'gone', '70', '4', '10', '0', '20', '0', '30', '0', '3', 'gone', '1', 'gone.dxf',
  '0', 'ENDBLK', '8', '0',
  '0', 'ENDSEC', '0', 'SECTION', '2', 'ENTITIES',
  '0', 'INSERT', '8', '0', '2', 'site', '10', '0', '20', '0',
  '0', 'INSERT', '8', '0', '2', 'gone', '10', '0', '20', '0',
  '0', 'ENDSEC', '0', 'EOF')
$hostFile = Join-Path $work 'host.dxf'
[IO.File]::WriteAllText($hostFile, (($groups -join "`n") + "`n"))
# In the driver's script: forward slashes.
$env:MITCAD_DRAFTING_DXF = $hostFile.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-xref-open.mitcad-ui'
Ui-StartApp 'drafting-xref-open' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting external references on opening driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting external references on opening driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Opened host.dxf: 1 external references loaded, 1 not found' 'the reference found was loaded'
Ui-ExpectLog 'warning 1 external reference' 'the reference not found was said in words'
Ui-ExpectLog 'TestDriver: done' 'the drawing opened with its references'
Ui-StopApp
Write-Host 'PASS: drafting external references on opening'
