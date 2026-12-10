# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/webbrowser/MainWindowComponentWeb.cpp
# check-all sources: tools/ui-scripts/isolated-insert.mitcad-ui app/framework/TestDriver.cpp
# Content added while Isolate is on (mitcad#4050, Cloud #1527) in the build
# VM, as tools/ui-isolated-insert-test.sh on Linux: the shared steps
# tools/ui-scripts/isolated-insert.mitcad-ui on the design and the download
# mitcad-cli makes in the work folder (tools/ui-scripts/hidden-parent-insert.json
# and isolated-insert-part.json). Fairlead:1 isolated and the root active,
# Component from Web's test command brings the download in as a new
# component of the root: it joins the isolation in the insert's undo step
# and the status bar says so; after OK in Move/Copy the note is said again
# and the new component is drawn.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-isolated-insert-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-isolated-insert'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$step = Join-Path $work 'PB300_mount.step'
$design = Join-Path $work 'fairlead.mitcad'
# The download's script with its path (forward slashes: a JSON text).
$partScript = Join-Path $work 'part.json'
$part = Get-Content -Raw (Join-Path $PSScriptRoot 'ui-scripts/isolated-insert-part.json')
Set-Content -Encoding ascii $partScript ($part.Replace('@STEP@', ($step -replace '\\', '/')))
$output = & $Cli run $partScript 2>&1
$status = $LASTEXITCODE
if ($status -eq 0) {
  $output = & $Cli run (Join-Path $PSScriptRoot 'ui-scripts/hidden-parent-insert.json') --save $design 2>&1
  $status = $LASTEXITCODE
}
if ($status -ne 0) { Ui-Fail "mitcad-cli: the files were not made: $($output -join ' / ')" }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/isolated-insert.mitcad-ui'
$env:MITCAD_TEST_WEB_FILE = $step
$env:MITCAD_WEB_DOWNLOADS_DIR = Join-Path $work 'downloads'
Ui-StartApp 'isolated-insert' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'isolated insert driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "isolated insert driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Isolation joined: PB300_mount:1 (by create_component)' 'the new component joins the isolation'
Ui-ExpectLog 'PB300_mount:1 was outside the isolation; added to it so the new component can be seen.' 'the status bar says so'
Ui-ExpectLog 'TestDriver: done' 'inserting while Isolate is on'
Ui-StopApp
Write-Host 'PASS: inserting while Isolate is on joins the isolation and says so'
