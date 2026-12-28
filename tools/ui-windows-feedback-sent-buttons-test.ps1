# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud/CloudController.cpp app/files/RemoteTask.cpp core/cloud tools/cli
# Report Sent's buttons after a report from Send Feedback (mitcad#7095) in
# the build VM, as tools/ui-feedback-sent-buttons-test.sh on Linux: the
# shared steps tools/ui-scripts/feedback-sent-buttons.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server), which
# holds the feedback policy's answer while Preview is pressed twice; the form
# says meanwhile that it waits for MitCad Cloud (mitcad#7148). Report
# Sent is closed with Open in MitCad Cloud, Close, Open Report and Escape;
# MitCad goes on after each, and the stand-in has each report once.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-feedback-sent-buttons-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feedback-sent-buttons'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$addressFile = Join-Path $work 'address'
$signedOutSent = Join-Path $work 'signed-out-sent.png'
$pressedTwice = Join-Path $work 'pressed-twice.png'
foreach ($old in @($addressFile, $signedOutSent, $pressedTwice)) {
  Remove-Item -Force -ErrorAction SilentlyContinue $old
}
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"") `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $service = (Get-Content -Raw $addressFile).Trim()
  $control = {
    param([string]$What, [string]$Body)
    Invoke-RestMethod -Method Post -ContentType 'application/json' -Body $Body -Uri "$service/fake/$What"
  }
  $env:MITCAD_CLOUD_SERVICE = $service
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1' # on for the run (off by default, mitcad#2322)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_TEST_LOG_URLS = '1'
  $env:MITCAD_TEST_WORK = $work
  $env:MITCAD_FEEDBACK_DESIGN = Join-Path $PSScriptRoot 'cli/tests/v1_boss.mitcad'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/feedback-sent-buttons.mitcad-ui'
  Ui-StartApp 'feedback-sent-buttons' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  $held = 'not-yet'
  for ($i = 0; $i -lt 900 -and -not $script:UiProcess.HasExited; $i++) {
    if ($held -eq 'not-yet' -and (Test-Path $signedOutSent)) {
      $null = & $control 'hold-answers' '{"of": "/feedback/policy"}'
      $held = 'yes'
    } elseif ($held -eq 'yes' -and (Test-Path $pressedTwice)) {
      $null = & $control 'hold-answers' '{}'
      $held = 'no'
    }
    Start-Sleep -Milliseconds 200
  }
  if (-not $script:UiProcess.HasExited) { Ui-Fail 'the steps timed out' }
  $script:UiProcess.WaitForExit()
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the steps failed: MitCad ended with exit code $exitCode"
  }
  if ($held -ne 'no') { Ui-Fail 'Preview was not pressed twice while the policy was held' }
  Ui-ExpectLog 'TestDriver: done' 'MitCad went on after each way out of Report Sent'
  $state = & $control 'feedback' '{}'
  $titles = @($state.reports | ForEach-Object { $_.title }) -join '; '
  if ($titles -ne 'Bug: Sent without an account; Bug: Pressed twice; Bug: Opened after; Bug: Closed with Escape') {
    Ui-Fail "the service has other reports than the four sent: $titles"
  }
  if (@($state.reports | Where-Object { $_.submits -ne 1 }).Count -ne 0) { Ui-Fail 'a report was not submitted once' }
  Write-Host 'ok   the service has the four reports, each submitted once'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host "PASS: Report Sent's buttons after Send Feedback"
