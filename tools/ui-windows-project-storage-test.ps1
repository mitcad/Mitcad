# SPDX-License-Identifier: MIT
# check-all sources: app/files/ProjectStorage.cpp app/files/ProjectDialogs.cpp app/files/ProjectSettings.cpp tools/ui-scripts/project-storage.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: app/files/MainWindowProjects.cpp app/cloud/MainWindowCloud.cpp app/MainWindowStart.cpp app/files/StartAddCard.cpp
# A project's Storage as one control (mitcad#2628) in the build VM, as
# tools/ui-project-storage-test.sh on Linux, against the stand-in for the
# service that mitcad-cli serves (cloud test-server), by the shared steps
# tools/ui-scripts/project-storage.mitcad-ui: New Project and Project
# Settings offer Local and Git while MitCad Cloud is off and MitCad Cloud
# too once it is on; New Project's MitCad Cloud opens its card; Project
# Settings' change Local -> MitCad Cloud moves the project; the stand-in
# received its design.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-project-storage-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-project-storage'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-project-storage-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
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

Write-Host '--- The project Lamp: a design in a folder, .gitattributes and .gitignore'
$lamp = Join-Path $work 'Lamp'
New-Item -ItemType Directory -Force (Join-Path $lamp 'parts') | Out-Null
$design = Join-Path $lamp 'parts\shade.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $Cli project create $lamp --author 'Windows Tester <windows@example.invalid>'
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the project was not made' }
$gitignore = Join-Path $lamp '.gitignore'
if (-not (Test-Path $gitignore -PathType Leaf)) { Set-Content -Encoding ascii $gitignore "build/`n" }
Write-Host 'ok   the project is made'

$addressFile = Join-Path $work 'address'
$script:Server = $null
function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}

try {
  Write-Host '--- The stand-in service'
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"") `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  Write-Host "ok   the stand-in service at $env:MITCAD_CLOUD_SERVICE"

  $env:MITCAD_TEST_KEYCHAIN = 'off'
  # The preference decides (off with fresh preferences), not the test hook:
  # the steps turn it on.
  Remove-Item Env:MITCAD_TEST_CLOUD_ENABLED -ErrorAction SilentlyContinue
  $env:MITCAD_CLOUD_AVAILABLE = '1' # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_CLOUD_SHOTS = (Join-Path $work 'shots').Replace('\', '/')
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $work.Replace('\', '/')
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/project-storage.mitcad-ui'
  Ui-StartApp 'project-storage' @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

  # What the stand-in received of the project Lamp: the design only.
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $files = @($state.files | Where-Object { $_.path -like '*/Lamp/*' } | ForEach-Object { $_.path })
  if (-not ($files | Where-Object { $_ -like '*/Lamp/parts/shade.mitcad' })) {
    Ui-Fail "the design did not reach the stand-in ($($files -join ', '))"
  }
  if ($files | Where-Object { $_ -like '*/Lamp/.gitignore' -or $_ -like '*/Lamp/.gitattributes' }) {
    Ui-Fail "a file that is not a design was uploaded ($($files -join ', '))"
  }
  Write-Host 'ok   the stand-in received the design and none of the other files'
  if (-not (Test-Path $gitignore -PathType Leaf)) { Ui-Fail 'the local project lost its .gitignore' }
  Write-Host 'ok   the local project kept its other files'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows project storage test'
