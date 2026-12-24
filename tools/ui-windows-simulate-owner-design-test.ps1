# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp core/model-api/src/simulation.rs
# check-all sources: core/model-api/src/simulation_report.rs core/fea/src/quality.rs
# check-all sources: tools/ui-scripts/simulate-owner-design.mitcad-ui tools/ui-scripts/simulate-owner-design.json
# An owner's design end to end in the Simulate workspace (mitcad#3352, mitcad#3881)
# in the build VM: the shared steps tools/ui-scripts/simulate-owner-design.mitcad-ui
# (also run by tools/ui-simulate-owner-design-test.sh on Linux and
# tools/ui-macos-simulate-owner-design-test.sh) on one of the owner's own
# designs of the private test files (MITCAD_DESIGN_CORPUS, a list of folders
# separated by ';'; never committed), found by its content id (the first 8
# hex digits of its SHA-256) and copied with its project's store (.mitcad\)
# into the test's own folder; mitcad-cli sets a static study of one of its
# bodies up (tools/ui-scripts/simulate-owner-design.json), and the app checks
# it, solves it, shows its results with the lowest and highest values
# marked, shows the mesh with its worst elements and saves the report.
# Skipped (77) without the design.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-simulate-owner-design-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-simulate-owner-design'),
  [string]$QtBin = '')
$designId = '025aacdc'
$design = $null
if ($env:MITCAD_DESIGN_CORPUS) {
  $folders = @($env:MITCAD_DESIGN_CORPUS -split ';' | Where-Object { $_ -and (Test-Path -PathType Container $_) })
  foreach ($folder in $folders) {
    $found = Get-ChildItem -Recurse -File -Filter '*.mitcad' $folder -ErrorAction SilentlyContinue |
      Where-Object { $_.FullName -notmatch '[\\/]\.mitcad[\\/]' } |
      Where-Object { (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLowerInvariant().StartsWith($designId) } |
      Select-Object -First 1
    if ($found) { $design = $found; break }
  }
}
if (-not $design) {
  Write-Host "SKIP: the owner's design $designId of the private test files (MITCAD_DESIGN_CORPUS) is not here"
  exit 77
}
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# Empty at the start, as the Linux test's own folder: a report an earlier
# run saved there would make Save Report ask whether to replace it.
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
# A folder of its own for each run: the copied store never nests in an
# earlier run's.
$project = Join-Path $work ('project-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $project | Out-Null
# The design and its project's store in the test's folder: the run writes
# nothing next to the private test files.
$store = Join-Path $design.DirectoryName '.mitcad'
if (Test-Path -PathType Container $store) { Copy-Item -Recurse $store (Join-Path $project '.mitcad') }
Copy-Item $design.FullName (Join-Path $project 'design.mitcad')
$study = Join-Path $project 'study.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/simulate-owner-design.json') --open (Join-Path $project 'design.mitcad') --save $study
if ($LASTEXITCODE -ne 0) { Ui-Fail 'mitcad-cli did not set the study up' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/simulate-owner-design.mitcad-ui'
Ui-StartApp 'simulate-owner-design' @('--ui=qt', '--no-mcp', '--open', $study)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(900000)) { Ui-Fail 'simulate owner design driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "simulate owner design driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' "the owner's design checked, solved, its results, mesh and report shown"
Ui-ExpectLog 'Simulation solved Lid: 1 load case(s), solved' "the owner's design meshed and solved"
$report = Join-Path $work 'lid-report.html'
if (-not (Test-Path $report)) { Ui-Fail 'no report written' }
$html = Get-Content -Raw -Encoding UTF8 $report
if (-not $html.Contains('<h1>Lid: simulation report</h1>')) { Ui-Fail 'the report has no title' }
if (-not $html.Contains('data:image/png;base64,')) { Ui-Fail 'the report has no picture of the view' }
Write-Host 'ok   the report written with its picture'
Ui-StopApp
Write-Host "PASS: an owner's design end to end in the Simulate workspace"
