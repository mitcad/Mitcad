# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp app/library core/cloud core/vcs
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp app/cloud/CloudController.cpp
# check-all sources: app/files/MainWindowLibraryManager.cpp core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/publish-library-cloud.mitcad-ui tools/ui-scripts/publish-library-cloud-bench.json app/web/ComponentView.cpp
# Publish to Library to MitCad Cloud (mitcad#2907) in the build VM, as
# tools/ui-publish-library-cloud-test.sh on Linux, against the stand-in for
# the service that mitcad-cli serves (cloud test-server, its libraries
# scenario), by the shared steps tools/ui-scripts/publish-library-cloud.mitcad-ui:
# the design Bench published to a new library, Garden Parts, made by MitCad
# in the documents folder's Libraries/garden-parts and sent to MitCad Cloud,
# in review; Git library (advanced) closed, its fields hidden until it is
# opened; Bench published again to the same library, its version raised to
# 0.1.1 by itself; the Library Manager opened on it. The stand-in holds both
# versions in review, each component with its 3D view and its table of sizes
# (mitcad#8141), and the library's folder both components.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-publish-library-cloud-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-publish-library-cloud'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-publish-library-cloud-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
# git's configuration of the test's own.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
# The Mitcad documents folder, where new libraries are made, and the
# libraries' MitCad Cloud projects: the test's own.
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
$env:MITCAD_COMMUNITY_LIBRARIES_DIR = Join-Path $work 'community-libraries'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null

Write-Host '--- The design Bench'
$design = Join-Path $work 'Bench.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/publish-library-cloud-bench.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
Write-Host 'ok   the design is made'

$addressFile = Join-Path $work 'address'
$script:Server = $null
function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}

try {
  Write-Host '--- The stand-in service'
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'libraries') `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  Write-Host "ok   the stand-in service at $env:MITCAD_CLOUD_SERVICE"

  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $work.Replace('\', '/')
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/publish-library-cloud.mitcad-ui'
  Ui-StartApp 'publish-library-cloud' @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

  # What the stand-in holds: garden-parts 0.1.0 (with the notes typed for
  # the reviewers) and 0.1.1, both in review.
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/libraries"
  $libraries = @($state.libraries | Where-Object { $_.key -ceq 'garden-parts' })
  if ($libraries.Count -ne 1) { Ui-Fail "the stand-in has no library garden-parts ($($state | ConvertTo-Json -Compress -Depth 6))" }
  $versions = @($libraries[0].versions | ForEach-Object { "$($_.version) $($_.state)" }) -join ', '
  if ($versions -cne '0.1.0 in_review, 0.1.1 in_review' -or $libraries[0].versions[0].notes -cne 'A garden bench.') {
    Ui-Fail "the stand-in does not hold the two versions in review ($versions)"
  }
  Write-Host 'ok   the stand-in holds both versions in review'
  # Each component's 3D view and table of sizes (mitcad#8141).
  foreach ($sent in @($libraries[0].versions[0].components.'bench', $libraries[0].versions[1].components.'bench',
                      $libraries[0].versions[1].components.'bench-2')) {
    $rows = @($sent.configuration.rows | ForEach-Object { "$($_.name) $($_.values.H)" }) -join ', '
    if (-not ($sent.viewer -gt 0) -or $sent.configuration.default -cne 'Long' -or $rows -cne 'Short 10 mm, Long 30 mm') {
      Ui-Fail "a component was sent without its 3D view or its table of sizes ($($libraries[0].versions | ConvertTo-Json -Compress -Depth 9))"
    }
  }
  Write-Host 'ok   each component has its 3D view and its table of sizes'
  # The library's folder in the documents folder: both components at 0.1.1.
  $manifestPath = Join-Path $env:MITCAD_PROJECTS_DIR 'Libraries\garden-parts\mitcad-library.json'
  if (-not (Test-Path $manifestPath)) { Ui-Fail 'the library was not made in the documents folder' }
  $manifest = Get-Content -Raw -Encoding UTF8 $manifestPath | ConvertFrom-Json
  $components = (@($manifest.components | ForEach-Object { $_.id }) | Sort-Object) -join ','
  if ($manifest.id -cne 'garden-parts' -or $manifest.name -cne 'Garden Parts' -or
      $manifest.library_version -cne '0.1.1' -or $components -cne 'bench,bench-2') {
    Ui-Fail "the library folder is not as published ($($manifest.id) $($manifest.library_version) $components)"
  }
  Write-Host 'ok   the library folder holds both components at 0.1.1'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Publish to Library to MitCad Cloud test'
