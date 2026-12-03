# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartActivity.cpp app/cloud/CloudActivity.cpp
# check-all sources: app/cloud/CloudController.cpp core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's MitCad Cloud card's Activity (mitcad#2347) in the build
# VM, as tools/ui-start-activity-test.sh on Linux: the shared steps
# tools/ui-scripts/start-activity.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario activity),
# with fresh preferences (MitCad Cloud off) and curl.exe as the browser of
# the sign-in and of the one-time web links: no Activity while off; Turn on
# MitCad Cloud and the card shows Ada's five newest entries, three unread,
# with the count; the count goes to 0; a click on the newest opens the
# publication's page; Show All; Sign Out removes the Activity.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-activity-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-activity'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'activity') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $env:MITCAD_START_PAGE = '1'
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  # The preference decides (off with fresh preferences), not the test hook.
  Remove-Item Env:MITCAD_TEST_CLOUD_ENABLED -ErrorAction SilentlyContinue
  $env:MITCAD_CLOUD_AVAILABLE = '1' # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_TEST_LOG_URLS = '1'
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-activity.mitcad-ui'
  Ui-StartApp 'start-activity' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail 'the shared Activity steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared Activity steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Cloud activity: 5 entries, 3 unread' 'the five newest entries, three unread'
  Ui-ExpectLog 'Start page activity: 3 unread: *vote Cable clip | vote Hex key holder | *comment Cable clip | *remix Cable clip | reply Sketch snaps to the wrong point' 'the card entries, the unread ones marked'
  Ui-ExpectLog 'Cloud activity: marked read 3, 0 unread' 'the entries shown marked read'
  Ui-ExpectLog 'Start page activity: open /m/a1' 'a click opens the publication page'
  Ui-ExpectLog 'Cloud activity: marked read all, 0 unread' 'Show All marks the feed read'
  Ui-ExpectLog 'Start page activity: hidden' 'no Activity once MitCad Cloud is off'
  Ui-ExpectLog 'TestDriver: done' 'the shared Activity steps'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: the Start page''s MitCad Cloud Activity'
