# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's Community row (mitcad#2335) in the build VM, as
# tools/ui-start-community-test.sh on Linux: the shared steps
# tools/ui-scripts/start-community.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario community),
# with fresh preferences (MitCad Cloud off) and curl.exe as the browser of
# the sign-in: no row while off; Turn on MitCad Cloud and the row appears;
# the cards, a chip, a card's tag and its chip (mitcad#2386) and the search
# box; a card's details and a tag of them; Copy to My
# Projects opens the new project, which the Projects list shows; Sign Out
# removes the row.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-community-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-community'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'community') `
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
  # View on the Web is logged, never opened.
  $env:MITCAD_TEST_LOG_URLS = '1'
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-community.mitcad-ui'
  Ui-StartApp 'start-community' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the shared Community steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared Community steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page community row: shown' 'the row once MitCad Cloud is on'
  Ui-ExpectLog 'Start page community cards: 5 of 5 ' 'the five publications as cards'
  Ui-ExpectLog 'Start page community cards: 2 of 2 ' 'the chip Tools narrows them'
  Ui-ExpectLog 'Cloud community: search all tagged printable' 'a card''s tag narrows them'
  Ui-ExpectLog 'Start page community cards: 2 of 2 (p5 Single-board computer case | p1 Planetary gear set)' 'the two tagged printable'
  Ui-ExpectLog 'Start page community tag removed: printable' 'the tag''s chip takes it away'
  Ui-ExpectLog 'Start page community cards: 1 of 1 (p1 Planetary gear set)' 'the search box narrows them'
  Ui-ExpectLog 'Cloud community: search "gear" tagged gears' 'a tag of the details narrows them'
  Ui-ExpectLog 'Start page community details: p1 Planetary gear set; license CC BY 4.0; copy' 'the details with Copy'
  Ui-ExpectLog 'Cloud community: copied p1 into Planetary gears' 'Copy to My Projects'
  Ui-ExpectLog 'Start page community row: hidden' 'no row once MitCad Cloud is off'
  Ui-ExpectLog 'TestDriver: done' 'the shared Community steps'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: the Start page''s Community row'
