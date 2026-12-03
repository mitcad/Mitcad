# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartProjectCard.cpp app/cloud/CloudSpaces.cpp app/cloud/SpaceData.cpp
# check-all sources: app/web/WebPage.cpp core/cloud core/gltf core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# The Start page's project card (mitcad#2363, mitcad#2387) in the build VM,
# as tools/ui-start-project-card-test.sh on Linux: the shared steps
# tools/ui-scripts/start-project-card.mitcad-ui against the stand-in for
# the service that mitcad-cli serves (cloud test-server --scenario groups),
# with fresh preferences (MitCad Cloud off) and curl.exe as the browser of
# the sign-in: Turn on MitCad Cloud; Terrace's card shows a draft; its
# tags' pencil edits the tags in place; its description's pencil edits the
# description in place; Publish... starts with that description and
# Publish makes a publication; the card then says Published.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-start-project-card-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-start-project-card'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$projects = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $projects | Out-Null
$env:MITCAD_PROJECTS_DIR = $projects
$addressFile = Join-Path $work 'address'
Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'groups') `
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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/start-project-card.mitcad-ui'
  Ui-StartApp 'start-project-card' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the shared project card steps timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the shared project card steps failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Start page project card: Terrace; tags none; draft' 'the card shows a draft'
  Ui-ExpectLog 'Start page project card tags: garden | deck' 'the pencil edits the tags'
  Ui-ExpectLog 'Start page project card description: A deck for the garden.' 'the pencil edits the description'
  Ui-ExpectLog 'Start page publish description: A deck for the garden.' 'Publish starts with the description'
  Ui-ExpectLog 'Start page publish: made p1' 'Publish makes a publication'
  Ui-ExpectLog 'Start page project card: Terrace; tags garden | deck; published' 'the card then says Published'
  Ui-ExpectLog 'TestDriver: done' 'the shared project card steps'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: the Start page''s project card'
