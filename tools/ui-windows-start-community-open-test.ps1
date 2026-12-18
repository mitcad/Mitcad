# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartGroups.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# check-all sources: app/projects/ProjectPicker.cpp app/files/MainWindowProjects.cpp app/files/MainWindowLocks.cpp
# The Start page's Community found and opened without copying (mitcad#2978)
# in the build VM, as tools/ui-start-community-open-test.sh on Linux: the
# shared steps tools/ui-scripts/start-community-open.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario community), with fresh preferences (MitCad Cloud off) and
# curl.exe as the browser of the sign-in: Open Project... without Browse
# Community... while off; Turn on MitCad Cloud; the card's Browse Community;
# a publication's Open read-only from the cache of Community parts, an edit
# refused with Copy to My Projects offered; opened again from the cache;
# Open Project... lists Browse Community... while on and not once signed out;
# Open leaves the service's projects as they were and makes no fork
# (mitcad#2983).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-community-open-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-community-open'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$parts = Join-Path $work 'parts'
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $parts
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
# The service's projects, every account's, as its state lists them.
function Service-Projects {
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  (@($state.projects) | Sort-Object) -join "`n"
}
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'community') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $projects = Service-Projects
  if (-not $projects) { Ui-Fail 'the stand-in service lists no projects' }
  $env:MITCAD_START_PAGE = '1'
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  # The preference decides (off with fresh preferences), not the test hook.
  Remove-Item Env:MITCAD_TEST_CLOUD_ENABLED -ErrorAction SilentlyContinue
  $env:MITCAD_CLOUD_AVAILABLE = '1' # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_TEST_LOG_URLS = '1'
  $env:MITCAD_COMMUNITY_PARTS_DIR = $parts
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-community-open.mitcad-ui'
  Ui-StartApp 'start-community-open' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the shared Community Open steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared Community Open steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page community: browse from the cloud card' 'the card''s Browse Community'
  Ui-ExpectLog 'Start page community details: p4 Hex key holder; license MIT; copy' 'the details with Copy and Open'
  Ui-ExpectLog 'Cloud community: part p4 fetched' 'Open fetches the publication into the cache'
  Ui-ExpectLog 'Community publication opened read-only: Hex key holder' 'its design read-only'
  Ui-ExpectLog 'Community publication tab: Hex key holder (Community, read-only)' 'its tab says so'
  Ui-ExpectLog 'Community publication: edit refused (read-only)' 'an edit refused'
  Ui-ExpectLog 'Message band action Copy to My Projects at ' 'Copy to My Projects offered'
  Ui-ExpectLog 'Cloud community: part p4 from the cache' 'opened again from the cache'
  Ui-ExpectLog 'Project picker Open a Project: browse community' 'Open Project''s Browse Community'
  Ui-ExpectLog 'Start page community: browse from Open Project' 'the Community shown from Open Project'
  Ui-ExpectLog 'TestDriver: done' 'the shared Community Open steps'
  Ui-StopApp
  $record = Get-ChildItem -Path $parts -Recurse -Filter 'community-part.json' -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $record) { Ui-Fail "no part kept in $parts" }
  if ((Service-Projects) -ne $projects) { Ui-Fail "Open changed the projects in MitCad Cloud: $(Service-Projects)" }
  $community = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/community"
  if (@($community.forks).Count -ne 0) { Ui-Fail 'Open made a fork' }
  if ($community.opens -ne 1) { Ui-Fail "opened from the service $($community.opens) times, expected 1" }
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: the Start page''s Community found and opened read-only'
