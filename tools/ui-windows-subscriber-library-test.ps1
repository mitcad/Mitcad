# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud app/library/PartPicker.cpp core/cloud core/vcs core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/subscriber-library.mitcad-ui
# MitCad's Pro and Enterprise libraries in Insert from Library (mitcad#6093,
# mitcad#7159) in the build VM, as tools/ui-subscriber-library-test.sh on
# Linux: the shared steps tools/ui-scripts/subscriber-library.mitcad-ui
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server --scenario subscriber-libraries), with a Pro library on this
# computer: Show Pro and Enterprise libraries cleared takes it out of the
# list with the catalog's, selected brings it back without a download; a
# part of it in the design gets another size meanwhile; MitCad Cloud's switch
# off lists it as any other. The Linux test also runs Update signed out.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-subscriber-library-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-subscriber-library'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-subscriber-library-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'libraries'
$env:MITCAD_COMMUNITY_LIBRARIES_DIR = Join-Path $work 'community-libraries'

$addressFile = Join-Path $work 'address'
$script:Server = $null
function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}
# Send-Control name json: one of the stand-in's controls.
function Send-Control([string]$Name, [string]$Json) {
  $null = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body $Json `
    -Uri "$($env:MITCAD_CLOUD_SERVICE)/fake/$Name"
}
# Add-Library id group count access: a library of `count` components in `group`.
function Add-Library([string]$Id, [string]$Group, [int]$Count, [string]$Access) {
  $components = @(1..$Count | ForEach-Object {
    $n = '{0:d2}' -f $_
    if ($Count -lt 10) { $n = "$_" }
    @{ id = "$Id-$n"; path = "parts/$Id-$n.mitcad"; name = "$Group $n"; category = 'all' }
  })
  $manifest = @{ format = 'mitcad-library'; version = 1; id = $Id; name = $Group; license = 'MIT'
    library_version = '1.0.0'; categories = @(@{ id = 'all'; name = $Group }); components = $components }
  Send-Control 'library-add' (@{ manifest = $manifest; design = @{} } | ConvertTo-Json -Compress -Depth 6)
  Send-Control 'library-access' (@{ library = $Id; version = '1.0.0'; access = $Access } | ConvertTo-Json -Compress)
}
# Test-Asked picture answer: the steps wait for this answer now.
function Test-Asked([string]$Picture, [string]$Answer) {
  return (Test-Path (Join-Path $work $Picture)) -and -not (Test-Path (Join-Path $work $Answer))
}
function Set-Answered([string]$Answer) { New-Item -ItemType File -Force (Join-Path $work $Answer) | Out-Null }

try {
  Write-Host '--- The stand-in service'
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'subscriber-libraries') `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  # Its address in the file, not only the file (as the Linux test waits).
  $address = ''
  for ($i = 0; $i -lt 100 -and -not $address; $i++) {
    if ($i -gt 0) { Start-Sleep -Milliseconds 100 }
    if (Test-Path $addressFile) { $address = "$(Get-Content -Raw $addressFile -ErrorAction SilentlyContinue)".Trim() }
  }
  if (-not $address) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = $address
  Write-Host "ok   the stand-in service at $env:MITCAD_CLOUD_SERVICE"

  Write-Host '--- precision-pins 1.0.0 in the library cache, as got during a subscription'
  # The command line has no sign-in: the version is open while it is got.
  Send-Control 'library-access' '{"library": "precision-pins", "version": "1.0.0", "access": "everyone"}'
  $fetch = @{ cmd = 'community_library_fetch'; service = $env:MITCAD_CLOUD_SERVICE; library = 'precision-pins'
    version = '1.0.0'; cache = $env:MITCAD_LIBRARIES_DIR.Replace('\', '/') } | ConvertTo-Json -Compress
  # Windows PowerShell passes a program no quotes that are not escaped.
  & $Cli cloud command $fetch.Replace('"', '\"')
  if ($LASTEXITCODE -ne 0) { Ui-Fail 'precision-pins 1.0.0 was not got' }
  Send-Control 'library-access' '{"library": "precision-pins", "version": "1.0.0", "access": "pro"}'
  # The level it would have been got with, kept beside the clone.
  $clone = Get-ChildItem -LiteralPath $env:MITCAD_LIBRARIES_DIR -Recurse -Depth 2 -Force -File -Filter 'HEAD' | Select-Object -First 1
  if (-not $clone) { Ui-Fail 'no clone of precision-pins in the library cache' }
  # (Each argument by its name: Windows PowerShell takes what follows
  # -NoNewline for its value, so the text was the path, one of no drive, and
  # -Encoding was unknown.)
  Set-Content -LiteralPath (Join-Path $clone.DirectoryName 'mitcad-access.json') -Value '{"1.0.0":"pro"}' -Encoding ascii -NoNewline
  Send-Control 'precision-pins' '{"version": "1.1.0", "access": "pro"}'
  Write-Host 'ok   precision-pins 1.0.0 on this computer, 1.1.0 for Pro subscribers in the service'

  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $work.Replace('\', '/')
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/subscriber-library.mitcad-ui'
  Ui-StartApp 'subscriber-library' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not $script:UiProcess.WaitForExit(200)) {
    if ($clock.Elapsed.TotalSeconds -gt 240) { Ui-Fail 'the driver timed out' }
    # Step 4: a Pro subscription while the script looks at the tile.
    if (Test-Asked 'subscribe.png' 'subscribed') {
      Send-Control 'library-subscription' '{"level": "pro"}'
      Set-Answered 'subscribed'
    }
    # Step 5: the script's picture asks for MitCad Cloud's switch off.
    if (Test-Asked 'switch-off.png' 'switched-off') {
      Send-Control 'library-subscription' '{}'
      Send-Control 'library-shown' '{"shown": false}'
      Set-Answered 'switched-off'
    }
    # Step 6: three libraries more, the switch on again.
    if (Test-Asked 'catalog-grows.png' 'catalog-grown') {
      Add-Library 'workshop-grid' 'Workshop' 50 'everyone'
      Add-Library 'drive-motors' 'Motors' 50 'pro'
      Add-Library 'lifting-gear' 'Lifting' 6 'enterprise'
      Send-Control 'library-shown' '{"shown": true}'
      Set-Answered 'catalog-grown'
    }
  }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'Part picker group Fasteners/Pins has none of the parts: All components' 'the check box takes the group away'
  Ui-ExpectLog 'Part picker group Favorites: 1 parts, first precision-pins/dowel-pin' 'the starred component is back with it'
  Ui-ExpectLog ': size M10x20 -> M10x30' 'another size of a component that is not listed'
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
} catch {
  # An error of a command here ended the test with no FAIL line, and the
  # test run's summary said nothing of the cause.
  Ui-Fail "line $($_.InvocationInfo.ScriptLineNumber): $("$_" -replace '\s+', ' ')"
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Pro and Enterprise libraries test'
