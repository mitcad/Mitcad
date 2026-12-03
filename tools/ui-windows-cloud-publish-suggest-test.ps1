# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/agent/ChatController.cpp app/agent/MainWindowChat.cpp core/cloud tools/cli tools/ui-scripts/cloud-publish-suggest.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp
# Suggest with AI in MitCad Cloud's publish form (mitcad#2609) in the build
# VM, as tools/ui-cloud-publish-suggest-test.sh on Linux, against the
# stand-in for the service that mitcad-cli serves (cloud test-server, its
# groups scenario for the gallery's categories), by the shared steps
# tools/ui-scripts/cloud-publish-suggest.mitcad-ui: no chat agent, so no
# Suggest with AI; live MCP's cloud_publish_suggest fills the add card's
# publish form (title, description with its Extra categories line, tags,
# category) and its note shows; an unknown category is refused; an edit
# takes the note away; Publish publishes what was filled, which the
# stand-in's gallery holds.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-publish-suggest-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-publish-suggest'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-cloud-publish-suggest-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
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

Write-Host '--- The project Garden with the design Bench'
$garden = Join-Path $work 'Garden'
New-Item -ItemType Directory -Force (Join-Path $garden 'parts') | Out-Null
$design = Join-Path $garden 'parts\Bench.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $Cli project create $garden --author 'Windows Tester <windows@example.invalid>'
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the project was not made' }
Write-Host 'ok   the project is made'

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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-publish-suggest.mitcad-ui'
  Ui-StartApp 'cloud-publish-suggest' @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

  # What the stand-in's gallery holds: one publication of Garden Bench with
  # the fields the AI filled on the add card.
  $gallery = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{}' `
    -Uri "$env:MITCAD_CLOUD_SERVICE/fake/community"
  $published = @($gallery.publications | Where-Object { ($_.project -split '/')[-1] -ceq 'Garden Bench' })
  if ($published.Count -ne 1) { Ui-Fail "Garden Bench was not published once ($($published.Count) publications)" }
  $made = $published[0]
  $description = "A slatted bench for the garden.`n`nExtra categories: Furniture, Garden"
  if ($made.title -cne 'Garden Bench' -or $made.description -cne $description -or
      (@($made.tags) -join ',') -cne 'outdoor,slatted-seat,garden' -or $made.category -cne 'Household') {
    Ui-Fail "the publication does not hold the fields the AI filled ($($made | ConvertTo-Json -Compress))"
  }
  Write-Host 'ok   the stand-in''s gallery holds the publication with the fields the AI filled'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Suggest with AI in MitCad Cloud''s publish form test'
