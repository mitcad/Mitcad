# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartAddCard.cpp app/MainWindowStart.cpp app/files/PublicationFiles.cpp
# check-all sources: core/cloud core/ffi/src/cloud.rs tools/cli tools/ui-scripts/cloud-publish-untitled.mitcad-ui
# Publish Design to MitCad Cloud... of an untitled design (owner
# 26.11.2026) in the build VM, as tools/ui-cloud-publish-untitled-test.sh on
# Linux, against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its groups scenario for the gallery's categories), by the
# shared steps tools/ui-scripts/cloud-publish-untitled.mitcad-ui: MitCad
# started on a new, untitled design; Publish asks no Save question, the
# design goes as the project Hook and is saved there; the stand-in holds the
# project Hook with the one design Hook.mitcad and its publication.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-publish-untitled-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-publish-untitled'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-cloud-publish-untitled-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
# git's configuration of the test's own: the project's author.
$gitConfig = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $gitConfig "[user]`n`tname = Windows Tester`n`temail = windows@example.invalid`n[init]`n`tdefaultBranch = main`n"
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_PROJECTS_DIR = Join-Path $work 'projects'
New-Item -ItemType Directory -Force $env:MITCAD_PROJECTS_DIR | Out-Null

$addressFile = Join-Path $work 'address'
$script:Server = $null
function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}

try {
  Write-Host '--- The stand-in service'
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'groups') `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  Write-Host "ok   the stand-in service at $env:MITCAD_CLOUD_SERVICE"

  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_CLOUD_SHOTS = (Join-Path $work 'shots').Replace('\', '/')
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $work.Replace('\', '/')
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-publish-untitled.mitcad-ui'
  Ui-StartApp 'cloud-publish-untitled' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

  # What the stand-in received: the project Hook with the one design
  # Hook.mitcad, published with a picture and a 3D view.
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $paths = @($state.files | ForEach-Object { $_.path })
  $projects = @($state.projects | Where-Object { ($_ -split '/')[-1] -ceq 'Hook' })
  $designs = @($paths | Where-Object { $_ -like '*/Hook/*' -and $_ -notlike '*/.mitcad/*' })
  if ($projects.Count -ne 1 -or $designs.Count -ne 1 -or $designs[0] -notlike '*/Hook/Hook.mitcad') {
    Ui-Fail "the stand-in did not receive the project Hook with its one design ($(($projects + $paths) -join ', '))"
  }
  Write-Host 'ok   the stand-in received the project Hook with its one design'
  $gallery = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{}' `
    -Uri "$env:MITCAD_CLOUD_SERVICE/fake/community"
  $published = @($gallery.publications | Where-Object { ($_.project -split '/')[-1] -ceq 'Hook' })
  if ($published.Count -ne 1 -or $published[0].title -cne 'Hook' -or [int]$published[0].pictures -lt 1 -or
      $published[0].viewer -ne $true) {
    Ui-Fail "the project Hook was not published once with a picture and a 3D view ($($published | ConvertTo-Json -Compress))"
  }
  Write-Host 'ok   the project Hook was published with a picture and a 3D view'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Publish an untitled design to MitCad Cloud test'
