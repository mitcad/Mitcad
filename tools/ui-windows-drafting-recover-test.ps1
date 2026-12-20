# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/drafting/src/recover.rs core/drafting/src/dxf/recover.rs core/drafting/src/audit.rs
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_dwg.rs
# check-all sources: tools/ui-scripts/drafting-recover.mitcad-ui
# Recover of a damaged DXF file (mitcad#5229) in the build VM: the steps
# tools/ui-scripts/drafting-recover.mitcad-ui on a synthetic plate written
# here cut inside its circle: File > Open refuses it and offers Recover,
# which is taken; the new design's drawing holds the two lines, the status
# line says what was mended, and its Model tab draws them.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-recover-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-recover'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# The plate cut inside its circle: a group code and its value a line each,
# the last code without its value or line break (with the break, the
# reader takes an empty value and opens the file).
$groups = @('0', 'SECTION', '2', 'HEADER', '9', '$INSUNITS', '70', '4', '0', 'ENDSEC', '0', 'SECTION', '2', 'ENTITIES',
  '0', 'LINE', '8', '0', '10', '0', '20', '0', '11', '100', '21', '0',
  '0', 'LINE', '8', '0', '10', '100', '20', '0', '11', '100', '21', '50',
  '0', 'CIRCLE', '8', '0', '10')
$cut = Join-Path $work 'cut.dxf'
[System.IO.File]::WriteAllText($cut, ($groups -join "`n"))
# In the driver's script: forward slashes.
$env:MITCAD_DRAFTING_CUT_DXF = $cut.Replace('\', '/')
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-recover.mitcad-ui'
Ui-StartApp 'drafting-recover' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'drafting Recover driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "drafting Recover driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Recover offered for cut.dxf: ' 'Recover was offered for the refused file'
Ui-ExpectLog 'Recover taken for cut.dxf' 'Recover was taken'
Ui-ExpectLog 'Recovered cut.dxf: Recovered 2 entities: ' 'the two lines were recovered'
Ui-ExpectLog 'TestDriver: drafting ink recover-model.png: ' 'the recovered lines were drawn'
Ui-ExpectLog 'TestDriver: done' 'the cut file was recovered and its Model tab drew it'
Ui-StopApp
Write-Host 'PASS: drafting Recover'
