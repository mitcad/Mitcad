# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/FileOpenFilter.cpp app/main.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# MitCad links (mitcad#2403) in the build VM, as tools/ui-cloud-links-test.sh
# on Linux, against the stand-in for the service that mitcad-cli serves
# (cloud test-server --scenario links): a fresh MitCad started with a link
# to someone else's public design, Cancel in the link's panel (mitcad#2459;
# the stand-in sent no file and forked nothing); then the shared steps
# tools/ui-scripts/cloud-links.mitcad-ui: a link to a project Ada edits
# opened without a question, a later start handing someone else's design's
# link to the running MitCad through the local socket (a named pipe here)
# and the other design chosen in the panel opened as a copy, a hostile link
# refused, links off and MitCad Cloud off said in words. Each start's link
# carries a hand-over id the wrapper got from the stand-in (mitcad#2460):
# the stand-in then holds received, cancelled and received, opened.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-links-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-links'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
$addressFile = Join-Path $work 'address'
$env:MITCAD_TEST_KEYCHAIN = 'off'
$env:MITCAD_TEST_CLOUD_ENABLED = '1'
$env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
$env:MITCAD_CLOUD_SHOTS = Join-Path $work 'shots'
$env:MITCAD_COMMUNITY_PARTS_DIR = Join-Path $work 'community-parts'
$env:MITCAD_TEST_STEP_MS = '100'
$script:Server = $null

# A fresh stand-in; its address and the links in the environment.
function Start-Server {
  Stop-Server
  Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'links') `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $project = { param($name) ($state.project_ids.PSObject.Properties | Where-Object { $_.Name -like "*/$name" } | Select-Object -First 1).Value }
  $file = { param($name) ($state.files | Where-Object { $_.name -eq $name } | Select-Object -First 1).id }
  $gearbox = & $project 'Gearbox'
  $env:MITCAD_LINK_OWN = "mitcad://cloud/open?project=$gearbox&file=$(& $file 'housing.mitcad')&version=1"
  $env:MITCAD_LINK_OTHER = "mitcad://cloud/open?project=$(& $project 'Hex key holder')&file=$(& $file 'hex-key-holder.mitcad')"
  $env:MITCAD_LINK_HOSTILE = "mitcad://cloud/open?project=$gearbox&host=127.0.0.1"
  if (-not $gearbox) { Ui-Fail 'no ids from the stand-in' }
  # A hand-over id, as the web page asks for one (mitcad#2460).
  $script:Handoff = (Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/api/v1/link-handoffs").id
  if (-not $script:Handoff) { Ui-Fail 'no hand-over id from the stand-in' }
}

# What MitCad reported to the start's hand-over id, in order ("received,opened").
function Get-HandoffStates {
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $reports = $state.handoffs.PSObject.Properties | Where-Object { $_.Name -eq $script:Handoff } | Select-Object -First 1
  if ($null -eq $reports) { return '' }
  return (@($reports.Value) -join ',')
}

function Stop-Server {
  if ($script:Server -and -not $script:Server.HasExited) { Stop-Process -Id $script:Server.Id -Force -ErrorAction SilentlyContinue }
  $script:Server = $null
}

function Fetched([string]$Field) {
  (Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state").$Field
}

function Wait-App([string]$What) {
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "$What timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "$What failed (exit code $exitCode)" }
}

try {
  # 1. A fresh MitCad's link to someone else's design, Cancel in its panel:
  # nothing fetched.
  Start-Server
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-links-cancel.mitcad-ui'
  Ui-StartApp 'cloud-links-cancel' @('--ui=qt', '--no-mcp', '--', "$env:MITCAD_LINK_OTHER&handoff=$script:Handoff")
  Wait-App 'the cancelled link'
  Ui-ExpectLog 'Cloud link panel: shown, 2 designs' "the panel listed the publication's designs"
  Ui-ExpectLog 'Cloud link: answer: cancel' 'Cancel answered'
  if ((Fetched 'blob_reads') -ne 0 -or (Fetched 'forks') -ne 0) { Ui-Fail 'the cancelled link fetched or forked' }
  Write-Host 'ok   Cancel fetched nothing'
  $heard = Get-HandoffStates
  if ($heard -ne 'received,cancelled') { Ui-Fail "the page heard $heard, not received,cancelled" }
  Write-Host 'ok   the page heard received, cancelled'
  Ui-StopApp

  # 2. The shared steps; a later start hands its link over and ends.
  Start-Server
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-links.mitcad-ui'
  Ui-StartApp 'cloud-links' @('--ui=qt', '--no-mcp', '--', "$env:MITCAD_LINK_OWN&handoff=$script:Handoff")
  Ui-ExpectLog 'Cloud link: opened version 1 of ' 'the link opened, version 1 beside it' 120
  # The later start is no test script's.
  $keptScript = $env:MITCAD_TEST_INPUT
  Remove-Item Env:MITCAD_TEST_INPUT
  $second = Start-Process -FilePath $script:UiApp -ArgumentList @('--', "`"$env:MITCAD_LINK_OTHER`"") -PassThru `
    -RedirectStandardError (Join-Path $script:UiOut 'cloud-links-second.log') -RedirectStandardOutput (Join-Path $script:UiOut 'cloud-links-second.out')
  # The handle kept from the start: without it PowerShell 5.1 gives no
  # exit code once the process has ended (as Wait-App does, mitcad#2455).
  $null = $second.Handle
  $env:MITCAD_TEST_INPUT = $keptScript
  if (-not $second.WaitForExit(60000)) { Stop-Process -Id $second.Id -Force; Ui-Fail 'the later start did not end' }
  if ($second.ExitCode -ne 0) { Ui-Fail "the later start ended with $($second.ExitCode)" }
  if (-not ((Get-Content -Raw (Join-Path $script:UiOut 'cloud-links-second.log')) -match 'Links: forwarded to the running MitCad')) {
    Ui-Fail 'the later start did not hand its link over'
  }
  Write-Host 'ok   a later start handed its link to the running MitCad and ended'
  Wait-App 'the shared MitCad links steps'
  Ui-ExpectLog 'Cloud link: answer: open (own project)' "a project of one's own opened without a question"
  Ui-ExpectLog 'Cloud link: the Projects panel shows housing.mitcad' 'the design selected in the Projects panel'
  Ui-ExpectLog 'Cloud link: answer: open, design hex-key-tray.mitcad' 'the design chosen in the panel'
  Ui-ExpectLog 'Cloud link: opened a copy of ' "someone else's design as a copy"
  Ui-ExpectLog 'parser: refused (unknown)' 'a hostile link refused'
  Ui-ExpectLog 'policy: refused (links are off)' 'links off'
  Ui-ExpectLog 'policy: refused (MitCad Cloud is off)' 'MitCad Cloud off'
  Ui-ExpectLog 'TestDriver: done' 'the shared MitCad links steps'
  $heard = Get-HandoffStates
  if ($heard -ne 'received,opened') { Ui-Fail "the page heard $heard, not received,opened" }
  Write-Host 'ok   the page heard received, opened'
  Ui-StopApp
} finally {
  Stop-Server
}
Write-Host 'PASS: MitCad links'
