# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# Feedback through MitCad Cloud (mitcad#1961) in the build VM, as
# tools/ui-feedback-cloud-test.sh on Linux: the shared steps
# tools/ui-scripts/feedback-cloud.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario feedback):
# without an account first (mitcad-cloud#36: the key registered, the
# report filed, My Reports with the reply, Open in MitCad Cloud), then
# signed in (curl.exe as the browser), Send Feedback goes to MitCad Cloud,
# a similar report with Me Too, the preview with Who Sees It, Send uploads
# the screenshot and the design's zip privately, My Reports with the team's
# reply, answered from there, and a file added to it (mitcad#7096).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-feedback-cloud-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feedback-cloud'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'feedback') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1' # on for the run (off by default, mitcad#2322)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_FEEDBACK_SHOTS = Join-Path $work 'shots'
  $env:MITCAD_FEEDBACK_DESIGN = Join-Path $PSScriptRoot 'cli/tests/v1_boss.mitcad'
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/feedback-cloud.mitcad-ui'
  Ui-StartApp 'feedback-cloud' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(270000)) { Ui-Fail 'the shared feedback steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared feedback steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Cloud identity: registered, installation' 'sent without an account: the key registered'
  Ui-ExpectLog 'My reports row: Bug: Sketch snaps to the wrong point; Needs info; Public; 1 replies' 'My Reports without an account'
  Ui-ExpectLog 'Cloud web link: opened' 'Open in MitCad Cloud'
  Ui-ExpectLog 'Cloud: signed in as Ada Example' 'signed in'
  Ui-ExpectLog 'Feedback Me Too taken: Fillet fails on a shelled body' 'Me Too on the similar report'
  Ui-ExpectLog 'Report to MitCad Cloud as Ada Example: text public, diagnostics public, screenshot private, logs private, design private, files private' 'Who Sees It preselected'
  Ui-ExpectLog 'Cloud report sent: issue 3, public, 2 attachments, new issue; 1 occurrences' 'sent as a new issue'
  Ui-ExpectLog 'My reports: opened in MitCad Cloud' 'signed in, Help > My Reports opens the web'
  Ui-ExpectLog 'My reports row: Bug: Fillet preview flickers; Needs info; Public; 1 replies' 'My Reports with the status'
  Ui-ExpectLog 'My reports answer sent: Bug: Fillet preview flickers' 'the answer to the team sent'
  Ui-ExpectLog 'My reports files sent' 'a file added to the sent report'
  Ui-ExpectLog 'TestDriver: done' 'the shared feedback steps'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: feedback through MitCad Cloud'
