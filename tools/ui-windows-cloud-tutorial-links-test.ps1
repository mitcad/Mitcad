# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/tutorials app/webbrowser core/cloud core/zip core/ffi/src/cloud.rs tools/cli
# MitCad Cloud tutorial links (mitcad#2401) in the build VM, as
# tools/ui-cloud-tutorial-links-test.sh on Linux, against the stand-in for
# the service that mitcad-cli serves (cloud test-server --scenario links: the
# course "Sketch basics"), with the web browser component the build made:
# a fresh MitCad started with a lesson's link, Cancel (the stand-in sent no
# package, nothing installed); then the shared steps
# tools/ui-scripts/cloud-tutorial-links.mitcad-ui: the course's link opened
# (signed in for the download, the course installed, its first lesson started
# under the strict policy), a later start handing a lesson's link to the
# running MitCad through the local socket (a named pipe here), Help >
# Tutorials listing the course, links off and MitCad Cloud off said in words;
# then the course hidden: its link refused and Update removing the installed
# copy (tools/ui-scripts/cloud-tutorial-links-hidden.mitcad-ui). The start's
# link of the first two carries a hand-over id the wrapper got from the
# stand-in (mitcad#2460): the stand-in then holds received, cancelled and
# received, opened.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-tutorial-links-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe -WebBrowser build\dev\browser-component [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$WebBrowser,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-tutorial-links'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $work
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
$addressFile = Join-Path $work 'address'
$env:MITCAD_TEST_KEYCHAIN = 'off'
$env:MITCAD_TEST_CLOUD_ENABLED = '1'
$env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
$env:MITCAD_CLOUD_SHOTS = Join-Path $work 'shots'
$env:MITCAD_TUTORIALS_DIR = Join-Path $work 'tutorials'
$env:MITCAD_TUTORIALS_WORK_DIR = Join-Path $work 'tutorial-designs'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'libraries'
# The component the build made, never the user's; no download.
$env:MITCAD_BROWSER_COMPONENT_DIR = $WebBrowser
$env:MITCAD_BROWSER_COMPONENTS_DIR = Join-Path $work 'components'
$env:MITCAD_WEB_PROFILE_DIR = Join-Path $work 'profile'
# A course from MitCad Cloud is not MitCad's public repository, and the
# Windows helpers have no sandbox yet (mitcad#2679): its lessons open in
# this test run all the same.
$env:MITCAD_TEST_UNSANDBOXED_TUTORIALS = '1'
$env:MITCAD_TEST_STEP_MS = '100'
$script:Server = $null
$script:Course = ''

# A fresh stand-in; its address, the course and its links in the environment.
function Start-Server {
  Stop-Server
  Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
  $script:Server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'links') `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $state = Invoke-RestMethod -Method Post -Uri "$env:MITCAD_CLOUD_SERVICE/fake/state"
  $script:Course = $state.tutorials.'Sketch basics'
  if (-not $script:Course) { Ui-Fail 'no course from the stand-in' }
  $env:MITCAD_LINK_COURSE = "mitcad://cloud/tutorial?publication=$($script:Course)"
  $env:MITCAD_LINK_LESSON = "mitcad://cloud/tutorial?publication=$($script:Course)&lesson=extrude-block"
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
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail "$What timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "$What failed (exit code $exitCode)" }
}

$cloudCourses = Join-Path $env:MITCAD_TUTORIALS_DIR '_cloud'
try {
  # 1. A fresh MitCad's lesson link, Cancel: nothing fetched.
  Start-Server
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-tutorial-links-cancel.mitcad-ui'
  Ui-StartApp 'cloud-tutorial-links-cancel' @('--ui=qt', '--no-mcp', '--', "$env:MITCAD_LINK_LESSON&handoff=$script:Handoff")
  Wait-App 'the cancelled lesson link'
  Ui-ExpectLog 'Cloud link: answer: cancel' 'Cancel answered'
  if ((Fetched 'package_reads') -ne 0) { Ui-Fail 'the cancelled link downloaded the course' }
  if (Test-Path $cloudCourses) { Ui-Fail 'the cancelled link installed something' }
  Write-Host 'ok   Cancel fetched nothing'
  $heard = Get-HandoffStates
  if ($heard -ne 'received,cancelled') { Ui-Fail "the page heard $heard, not received,cancelled" }
  Write-Host 'ok   the page heard received, cancelled'
  Ui-StopApp

  # 2. The shared steps; a later start hands a lesson's link over and ends.
  Start-Server
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-tutorial-links.mitcad-ui'
  Ui-StartApp 'cloud-tutorial-links' @('--ui=qt', '--no-mcp', '--', "$env:MITCAD_LINK_COURSE&handoff=$script:Handoff")
  Ui-ExpectLog 'Tutorial page says: started sketch' 'the first lesson started' 180
  # The later start is no test script's.
  $keptScript = $env:MITCAD_TEST_INPUT
  Remove-Item Env:MITCAD_TEST_INPUT
  $second = Start-Process -FilePath $script:UiApp -ArgumentList @('--', "`"$env:MITCAD_LINK_LESSON`"") -PassThru `
    -RedirectStandardError (Join-Path $script:UiOut 'cloud-tutorial-links-second.log') -RedirectStandardOutput (Join-Path $script:UiOut 'cloud-tutorial-links-second.out')
  # The handle kept from the start: without it PowerShell 5.1 gives no
  # exit code once the process has ended (as Wait-App does, mitcad#2455).
  $null = $second.Handle
  $env:MITCAD_TEST_INPUT = $keptScript
  if (-not $second.WaitForExit(60000)) { Stop-Process -Id $second.Id -Force; Ui-Fail 'the later start did not end' }
  if ($second.ExitCode -ne 0) { Ui-Fail "the later start ended with $($second.ExitCode)" }
  if (-not ((Get-Content -Raw (Join-Path $script:UiOut 'cloud-tutorial-links-second.log')) -match 'Links: forwarded to the running MitCad')) {
    Ui-Fail 'the later start did not hand its link over'
  }
  Write-Host 'ok   a later start handed its link to the running MitCad and ended'
  Wait-App 'the shared tutorial links steps'
  Ui-ExpectLog "Cloud link: course $($script:Course) version 1 installed" 'the course installed'
  Ui-ExpectLog 'Tutorial page says: policy blocked script-src-elem' 'the remote script refused'
  Ui-ExpectLog 'Tutorial page says: eval refused' 'eval refused'
  Ui-ExpectLog 'Tutorial: opened Extrude a block' 'the second lesson opened'
  Ui-ExpectLog 'policy: refused (links are off)' 'links off'
  Ui-ExpectLog 'policy: refused (MitCad Cloud is off)' 'MitCad Cloud off'
  Ui-ExpectLog 'TestDriver: done' 'the shared tutorial links steps'
  if ((Fetched 'package_reads') -ne 1) { Ui-Fail 'the course was not downloaded exactly once' }
  $heard = Get-HandoffStates
  if ($heard -ne 'received,opened') { Ui-Fail "the page heard $heard, not received,opened" }
  Write-Host 'ok   the page heard received, opened'
  $page = Join-Path $cloudCourses "$($script:Course)/tutorials/first-sketch/index.html"
  if (-not (Test-Path $page)) { Ui-Fail 'the course is not in its folder' }
  Ui-StopApp

  # 3. The course hidden on the same stand-in: its link refused, Update
  # removes the installed copy.
  $null = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{"title": "Sketch basics"}' `
    -Uri "$env:MITCAD_CLOUD_SERVICE/fake/tutorials-hide"
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-tutorial-links-hidden.mitcad-ui'
  Ui-StartApp 'cloud-tutorial-links-hidden' @('--ui=qt', '--no-mcp')
  Wait-App 'the hidden course'
  Ui-ExpectLog 'Cloud link: not opened: not_found' 'the hidden course refused'
  Ui-ExpectLog 'TestDriver: done' 'the hidden course steps'
  if (Test-Path (Join-Path $cloudCourses $script:Course)) { Ui-Fail 'Update did not remove the hidden course' }
  Write-Host "ok   the hidden course's copy removed"
  Ui-StopApp
} finally {
  Stop-Server
}
Write-Host 'PASS: MitCad Cloud tutorial links'
