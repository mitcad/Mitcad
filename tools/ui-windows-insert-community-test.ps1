# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# Insert from Community (mitcad#2360) in the build VM, as
# tools/ui-insert-community-test.sh on Linux: the shared steps
# tools/ui-scripts/insert-community.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario community),
# with fresh preferences (MitCad Cloud off) and curl.exe as the browser of
# the sign-in: no Community source while off; Turn on MitCad Cloud; Insert
# from Community in its own window with the published projects only, Show
# drafts, the search; Insert inserts the part linked with its license and
# attribution in its properties, as one undo step; again from the cache;
# Sign Out takes the Community source away.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-insert-community-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-insert-community'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$parts = Join-Path $work 'parts'
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $parts
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'community') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  # The preference decides (off with fresh preferences), not the test hook.
  Remove-Item Env:MITCAD_TEST_CLOUD_ENABLED -ErrorAction SilentlyContinue
  $env:MITCAD_CLOUD_AVAILABLE = '1' # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
  Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $script:UiThumbnails = Join-Path $work 'thumbnails' # the library gives it to the app (mitcad#6347)
  $env:MITCAD_COMMUNITY_PARTS_DIR = $parts
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/insert-community.mitcad-ui'
  Ui-StartApp 'insert-community' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the shared Insert from Community steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared Insert from Community steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Insert from Community button: Insert (off)' 'its own window, Insert off until a card is chosen'
  Ui-ExpectLog 'Insert from Community cards: 5 of 5 ' 'the five published projects as cards'
  Ui-ExpectLog 'Desk organizer (draft)' 'Show drafts lists the draft, marked'
  Ui-ExpectLog 'Insert from Community details: p4 Hex key holder; license MIT; insert' 'the details with Insert'
  Ui-ExpectLog 'Inserted component hex-key-holder (linked) from the Community p4, license MIT' 'the part inserted linked'
  Ui-ExpectLog 'Insert from Community properties of hex-key-holder: Title, Author, License, Attribution,' 'its license and attribution kept'
  Ui-ExpectLog 'Undo: Insert Hex key holder from the Community' 'one undo step'
  Ui-ExpectLog 'Cloud community: part p4 from the cache' 'inserted again from the cache'
  Ui-ExpectLog 'TestDriver: done' 'the shared Insert from Community steps'
  Ui-StopApp
  $record = Get-ChildItem -Path $parts -Recurse -Filter 'community-part.json' -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $record) { Ui-Fail "no part kept in $parts" }
  $attribution = Join-Path $record.DirectoryName 'ATTRIBUTION.txt'
  if (-not (Select-String -Path $attribution -SimpleMatch 'Hex key holder by Cleo Example' -Quiet)) {
    Ui-Fail "the part's attribution in $($record.DirectoryName)"
  }
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: Insert from Community'
