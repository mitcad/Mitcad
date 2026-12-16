# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/TimelineHistoryList.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/hide-renamed-bodies-reported.mitcad-ui
# Hiding and showing the bodies of an imported assembly whose items are
# renamed (mitcad#4110, GitHub mitcad/Mitcad#1430: 0.85.0 ended with
# std::bad_alloc at the first eye on Windows), in the build VM: the shared
# steps tools/ui-scripts/hide-renamed-bodies-reported.mitcad-ui (also run by
# tools/ui-hide-renamed-bodies-reported-test.sh) on the reported design of
# the private test files (MITCAD_MITCAD_REPORTED, github-1430; never
# committed; found by its content id and copied into the test's folder):
# its features renamed, each body hidden and shown again by its feature's
# eye in the History list, the log naming each as it is named, and the
# process's committed memory flat over two more rounds. Skipped (77)
# without the design.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-hide-renamed-bodies-reported-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-hide-renamed-bodies-reported'),
  [string]$QtBin = '')
$reportedRoot = $env:MITCAD_MITCAD_REPORTED
$reported = $null
if ($reportedRoot -and (Test-Path -LiteralPath (Join-Path $reportedRoot 'github-1430'))) {
  # The design by its content id: the first 8 hex digits of its SHA-256.
  $reported = Get-ChildItem -LiteralPath (Join-Path $reportedRoot 'github-1430') -File -Filter '*.mitcad' |
    Where-Object { (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.Substring(0, 8).ToLowerInvariant() -eq 'ea05c23d' } |
    Select-Object -First 1
}
if (-not $reported) {
  Write-Host 'SKIP: the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1430) is not here'
  exit 77
}
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# The design in the test's folder: the run writes nothing next to the
# private test files.
$design = Join-Path $work 'reported.mitcad'
Copy-Item -LiteralPath $reported.FullName -Destination $design -Force
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/hide-renamed-bodies-reported.mitcad-ui'
Ui-StartApp 'hide-renamed-bodies-reported' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'hide renamed bodies driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "hide renamed bodies driver failed (exit code $exitCode)"
}
# The names are checked by the driver itself (the log file's encoding is
# not this script's concern): every step passed.
Ui-ExpectLog 'TestDriver: footprint after_first_round' 'the memory after the first round captured'
Ui-ExpectLog 'TestDriver: done' 'every body hidden and shown, the memory flat'
Ui-StopApp
Write-Host 'PASS: hiding and showing renamed bodies of the reported assembly'
