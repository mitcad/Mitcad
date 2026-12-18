# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172, GitHub
# mitcad/Mitcad#1702) in the build VM, as
# tools/ui-view-anaglyph-brightness-test.sh on Linux: the shared steps
# tools/ui-scripts/view-anaglyph-brightness.mitcad-ui on the block that
# mitcad-cli makes (tools/ui-scripts/view-anaglyph.json): the background and
# the front face's mean luminance with View > Anaglyph 3D on within 5 % of
# the mono picture's, in the Dark theme in Shaded, Shaded with Visible
# Edges and Wireframe, and in the Light theme.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-view-anaglyph-brightness-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-view-anaglyph-brightness'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'block.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/view-anaglyph.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the block was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/view-anaglyph-brightness.mitcad-ui'
Ui-StartApp 'view-anaglyph-brightness' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail 'anaglyph brightness driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "anaglyph brightness driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'Anaglyph 3D as bright as the mono picture'
Ui-StopApp
Write-Host 'PASS: Anaglyph 3D brightness'
