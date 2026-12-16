# SPDX-License-Identifier: MIT
# check-all sources: app/resources/layout/default.json app/files/MainWindowProjectMenu.cpp app/files/ProjectMenu.cpp
# check-all sources: app/cloud/AccountIndicator.cpp core/cloud tools/cli tools/ui-scripts/file-menu.mitcad-ui
# The File menu of mitcad#2628 in the build VM, as tools/ui-file-menu-test.sh
# on Linux, by the shared steps tools/ui-scripts/file-menu.mitcad-ui
# against the stand-in for MitCad Cloud that mitcad-cli serves (cloud
# test-server): with no project, in a MitCad Cloud project (an untitled
# design published as Hook) with its Sync, Open in Browser and Close
# Project, and in the Local project Rama made here.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-file-menu-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-file-menu'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-file-menu-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $work 'local') | Out-Null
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

function Invoke-Cli([string[]]$Arguments) {
  Ui-Run $Cli @Arguments *> (Join-Path $work 'cli.log')
  if ($LASTEXITCODE -ne 0) {
    Get-Content (Join-Path $work 'cli.log') | Write-Host
    Ui-Fail "mitcad-cli $($Arguments -join ' ')"
  }
}

$addressFile = Join-Path $work 'address'
$script:Server = $null
function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}

try {
  Write-Host '--- The Local project Rama with its design plate.mitcad'
  $plate = Join-Path $work 'plate.json'
  Set-Content -Encoding ascii $plate '[{"comment": "A design of the Local project."}]'
  $rama = Join-Path $work 'local\Rama'
  Invoke-Cli @('project', 'init', $rama, '--author', 'Windows Tester <windows@example.invalid>')
  Invoke-Cli @('run', $plate, '--save', (Join-Path $rama 'plate.mitcad'))
  Write-Host 'ok   the Local project Rama'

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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/file-menu.mitcad-ui'
  Ui-StartApp 'file-menu' @('--ui=qt', '--no-mcp')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows File menu test'
