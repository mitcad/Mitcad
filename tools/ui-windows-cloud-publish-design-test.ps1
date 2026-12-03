# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/projects/ProjectsPanel.cpp core/cloud core/ffi/src/cloud.rs tools/cli tools/ui-scripts/cloud-publish-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# check-all sources: app/files/PublicationFiles.cpp
# Publish Design to MitCad Cloud... (mitcad#2470, mitcad#2480, mitcad#2487)
# in the build VM, as tools/ui-cloud-publish-design-test.sh on Linux,
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its groups scenario for the gallery's categories), by the
# shared steps tools/ui-scripts/cloud-publish-design.mitcad-ui: a project
# with two designs and a note; the design Bench published as a project of
# its own through the Start page's add card, with tags, and published in the
# gallery at once; the stand-in received one project, Bench, with the one
# design and the tags, and its publication with the card's words, a picture
# and a 3D view; the local project is unchanged.
#
# The test's folders are under the system's temporary folder, outside any git
# checkout (mitcad#1574).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-publish-design-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-publish-design'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $env:TEMP ('mitcad-ui-cloud-publish-design-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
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

# The project's files that are not hidden (no part of the path starts with
# a dot), each with its SHA-256, one line each.
function Get-Snapshot([string]$Root) {
  $rootFull = (Resolve-Path -LiteralPath $Root).Path
  $lines = Get-ChildItem -LiteralPath $rootFull -Recurse -File -Force | ForEach-Object {
    $relative = $_.FullName.Substring($rootFull.Length + 1).Replace('\', '/')
    $hidden = @($relative.Split('/') | Where-Object { $_.StartsWith('.') }).Count -gt 0
    if (-not $hidden) { "$relative $((Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash)" }
  } | Sort-Object
  return ($lines -join "`n")
}

Write-Host '--- The project Garden: two designs and a note'
$garden = Join-Path $work 'Garden'
New-Item -ItemType Directory -Force (Join-Path $garden 'parts') | Out-Null
$design = Join-Path $garden 'parts\Bench.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/panel-message-top.json') --save (Join-Path $garden 'table.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the second design was not made' }
Set-Content -Encoding ascii (Join-Path $garden 'notes.txt') "a note`n"
& $Cli project create $garden --author 'Windows Tester <windows@example.invalid>'
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the project was not made' }
$before = Get-Snapshot $garden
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
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-publish-design.mitcad-ui'
  Ui-StartApp 'cloud-publish-design' @('--ui=qt', '--no-mcp', '--open', $design)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
  Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

  # What the stand-in received: one project Bench with the one design and
  # its tags; nothing of the project Garden.
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $paths = @($state.files | ForEach-Object { $_.path })
  $projects = @($state.projects | Where-Object { ($_ -split '/')[-1] -ceq 'Bench' })
  $designs = @($paths | Where-Object { $_ -like '*/Bench/*' -and $_ -notlike '*/.mitcad/*' })
  $fromGarden = @($paths | Where-Object { $_ -like '*/Garden/*' })
  if ($projects.Count -ne 1 -or $designs.Count -ne 1 -or $designs[0] -notlike '*/Bench/Bench.mitcad' -or
      $fromGarden.Count -ne 0) {
    Ui-Fail "the stand-in did not receive exactly one project with the one design ($(($projects + $paths) -join ', '))"
  }
  Write-Host 'ok   the stand-in received one project with the one design'
  # The tags typed on the card, kept on the project by its path.
  $tagged = @()
  if ($state.tags) {
    $tagged = @($state.tags.PSObject.Properties | Where-Object { ($_.Name -split '/')[-1] -ceq 'Bench' })
  }
  if ($tagged.Count -ne 1 -or (@($tagged[0].Value) -join ',') -cne 'outdoor,slatted-seat') {
    Ui-Fail "the project did not keep its tags ($(($tagged | ForEach-Object { "$($_.Name): $(@($_.Value) -join ', ')" }) -join '; '))"
  }
  Write-Host 'ok   the project kept its tags'
  # Published in one go (mitcad#2487): one publication of Bench with the
  # card's words, a picture and a 3D view.
  $gallery = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{}' `
    -Uri "$env:MITCAD_CLOUD_SERVICE/fake/community"
  $published = @($gallery.publications | Where-Object { ($_.project -split '/')[-1] -ceq 'Bench' })
  if ($published.Count -ne 1) { Ui-Fail "the copy was not published once ($($published.Count) publications)" }
  $made = $published[0]
  if ($made.title -cne 'Bench' -or $made.description -cne 'A slatted garden bench.' -or
      (@($made.tags) -join ',') -cne 'outdoor,slatted-seat' -or $made.category -cne 'Mechanical' -or
      [int]$made.pictures -lt 1 -or $made.viewer -ne $true) {
    Ui-Fail "the publication is not the card's ($($made | ConvertTo-Json -Compress))"
  }
  Write-Host 'ok   the copy was published with its words, a picture and a 3D view'
  if ((Get-Snapshot $garden) -ne $before) { Ui-Fail 'the local project changed' }
  Write-Host 'ok   the local project is unchanged'
} finally {
  Stop-Server
}

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Publish Design to MitCad Cloud test'
