# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartGroups.cpp core/cloud core/ffi/src/cloud.rs tools/cli tools/ui-scripts/cloud-move-project.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# Move Project to MitCad Cloud... (mitcad#2467, mitcad#2486) in the build
# VM, as tools/ui-cloud-move-project-test.sh on Linux, against the stand-in
# for the service that mitcad-cli serves (cloud test-server), by the shared
# steps tools/ui-scripts/cloud-move-project.mitcad-ui: a project with a
# design in a folder and its .gitattributes and .gitignore; the Start
# page's add card in its move form lists the design and says the other
# files stay; it is moved with tags; after the move the band says where it
# went; the stand-in received the design and none of the other files, and
# the project keeps the tags.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-move-project-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-move-project'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-cloud-move-project-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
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
# A release marked in it (mitcad#6480): its file stays here.
$releases = Join-Path $lamp '.mitcad\releases'
New-Item -ItemType Directory -Force $releases | Out-Null
Set-Content -Encoding ascii (Join-Path $releases '0123456789ab.json') '{}'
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
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $env:MITCAD_CLOUD_SHOTS = (Join-Path $work 'shots').Replace('\', '/')
  # Forward slashes, as the app writes paths.
  $env:MITCAD_TEST_WORK = $work.Replace('\', '/')
  $env:MITCAD_TEST_STEP_MS = '100'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-move-project.mitcad-ui'
  Ui-StartApp 'cloud-move-project' @('--ui=qt', '--no-mcp', '--open', $design)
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
  if ($files | Where-Object { $_ -like '*/Lamp/.gitignore' -or $_ -like '*/Lamp/.gitattributes' -or $_ -like '*/Lamp/.mitcad/releases/*' }) {
    Ui-Fail "a file that is not a design was uploaded ($($files -join ', '))"
  }
  Write-Host 'ok   the stand-in received the design and none of the other files'
  # The tags typed on the card, kept on the project Lamp by its path.
  $tagged = @()
  if ($state.tags) {
    $tagged = @($state.tags.PSObject.Properties | Where-Object { ($_.Name -split '/')[-1] -ceq 'Lamp' })
  }
  if ($tagged.Count -ne 1 -or (@($tagged[0].Value) -join ',') -cne 'desk-lamp,lighting') {
    Ui-Fail "the project did not keep its tags ($(($tagged | ForEach-Object { "$($_.Name): $(@($_.Value) -join ', ')" }) -join '; '))"
  }
  Write-Host 'ok   the project kept its tags'
  if (-not (Test-Path $gitignore -PathType Leaf)) { Ui-Fail 'the local project lost its .gitignore' }
  Write-Host 'ok   the local project kept its other files'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Move Project to MitCad Cloud test'
