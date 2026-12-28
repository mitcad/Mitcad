# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/model-api/src/drafting_xref_edit.rs core/drafting/src/xref.rs core/drafting/src/xref core/drafting/src/command/xref_cmds.rs core/drafting/src/command/xref_edit_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references clipped, opened and edited in place
# (mitcad#5215) in the build VM: the steps
# tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-xref.json: Drawing1, empty),
# saved beside site.dxf (from tools/ui-scripts/drafting-xref-site.json)
# and a read-only copy of it, locked.dxf: site clipped and inverted, Edit
# Reference refused on locked, a line saved into site.dxf with Edit
# Reference and Close Reference, Open Reference opening site.dxf in a tab
# of its own.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-xref-clip-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-xref-clip-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'drafting.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-xref.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The referenced drawing, written as site.dxf beside the design, and its
# read-only copy.
$site = Join-Path $work 'site.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-xref-site.json') --save $site
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the referenced drawing was not made' }
& $Cli convert $site (Join-Path $work 'site.dxf')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the referenced drawing was not written as DXF' }
$locked = Join-Path $work 'locked.dxf'
if (Test-Path $locked) { Set-ItemProperty -Path $locked -Name IsReadOnly -Value $false }
Copy-Item -Force (Join-Path $work 'site.dxf') $locked
Set-ItemProperty -Path $locked -Name IsReadOnly -Value $true
# In the model's JSON command: forward slashes.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-xref-clip-edit.mitcad-ui'
Ui-StartApp 'drafting-xref-clip-edit' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'drafting external references clip and edit driver timed out' }
$exitCode = $script:UiProcess.ExitCode
Set-ItemProperty -Path $locked -Name IsReadOnly -Value $false
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting external references clip and edit driver failed (exit code $exitCode)"
}
Ui-ExpectLog '"message":"Clipped 1 reference.' 'the reference was clipped'
Ui-ExpectLog 'drawing file locked.dxf is read-only' 'the read-only file was refused in words'
Ui-ExpectLog '"message":"Saved site into site.dxf' 'the edit was saved into the file'
Ui-ExpectLog 'Opened site.dxf as the drawing' 'Open Reference opened the file'
Ui-ExpectLog 'TestDriver: done' 'the references were clipped, edited and opened'
if (-not (Test-Path (Join-Path $work 'site.bak'))) { Ui-Fail 'the previous content of site.dxf was not kept as site.bak' }
Ui-StopApp
Write-Host 'PASS: drafting external references clipped, opened and edited in place'
