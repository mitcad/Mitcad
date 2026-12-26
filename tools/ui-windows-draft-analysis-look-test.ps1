# SPDX-License-Identifier: MIT
# check-all sources: app/commands/DraftAnalysis.cpp app/commands/InspectCommands.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp app/view/DepthWrite.cpp tools/ui-scripts/draft-analysis-look.mitcad-ui
# check-all sources: tools/ui-scripts/draft-analysis-refine.mitcad-ui app/view/HiddenEdgeLines.cpp
# Draft Analysis' refinement and look (mitcad#6673, GitHub
# mitcad/Mitcad#1798) in the build VM, as
# tools/ui-draft-analysis-look-test.sh on Linux, which says what the shared
# steps check: tools/ui-scripts/draft-analysis-refine.mitcad-ui and
# tools/ui-scripts/draft-analysis-look.mitcad-ui on the stepped part
# mitcad-cli makes in the work folder, Docked, then the look again Floating
# on the design saved.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-draft-analysis-look-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-draft-analysis-look'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'draft-look.mitcad'
$output = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/draft-analysis-look.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli: the stepped part was not made: $($output -join ' / ')" }
$refine = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/draft-analysis-refine.mitcad-ui')
$look = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/draft-analysis-look.mitcad-ui')
Set-Content -Path (Join-Path $work 'docked.mitcad-ui') -Value ($refine + "`n" + $look) -Encoding ASCII
Set-Content -Path (Join-Path $work 'floating.mitcad-ui') -Value $look -Encoding ASCII
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
foreach ($chrome in 'docked', 'floating') {
  $env:MITCAD_TEST_INPUT = Join-Path $work "$chrome.mitcad-ui"
  Ui-StartApp "draft-analysis-look-$chrome" @('--ui=qt', '--no-mcp', "--chrome=$chrome", '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(160000)) { Ui-Fail "draft analysis look driver timed out ($chrome)" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "draft analysis look driver failed ($chrome, exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "the classes, their shade and the bodies' edges ($chrome)"
  Ui-StopApp
}
$saved = Get-Content -Raw $design
if (-not $saved.Contains('"deviation": 0.5')) { Ui-Fail 'no surface deviation in the saved analysis' }
Write-Host 'ok   the refinement is in the saved file'
Write-Host 'PASS: Draft Analysis is refined, shaded and drawn under the edges of its bodies'
