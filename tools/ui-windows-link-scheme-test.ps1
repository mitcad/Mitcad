# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/LinkScheme.cpp app/cloud/LinkScheme.hpp app/cloud/LinkSchemeSystem.cpp app/cloud/MainWindowLinkScheme.cpp app/cloud/CloudLinks.cpp app/main.cpp
# Whether MitCad Cloud links reach this MitCad (mitcad#2450) in the build VM,
# as tools/ui-link-scheme-test.sh on Linux, in a scratch registry key of the
# test's own (MITCAD_TEST_LINK_SCHEME: HKEY_CURRENT_USER\Software\
# MitcadTest\<name>\Classes, removed at the end), never the user's Classes:
#   1. MitCad Cloud on, the links given to another mitcad.exe: the question;
#      Don't ask again, Not Now; Preferences > Links says another MitCad,
#      Make This MitCad Open Links writes this mitcad.exe's command and says
#      this MitCad (tools/ui-scripts/link-scheme-ask.mitcad-ui).
#   2. The links given to the other one again: Don't ask again kept over the
#      restart, nothing asked (link-scheme-kept.mitcad-ui).
#   3. Nothing takes the links: the question, Register: the installer's keys
#      in the scratch Classes (link-scheme-register.mitcad-ui).
#   4. MitCad Cloud off: nothing asked (link-scheme-cloud-off.mitcad-ui).
#   5. A later start with a link hands it to the running MitCad through the
#      named pipe and ends (mitcad#2403, link-handover.mitcad-ui).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-link-scheme-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-link-scheme'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$name = "ui-link-scheme-$PID"
$testKey = "HKCU:\Software\MitcadTest\$name"
$classes = "$testKey\Classes"
$other = Join-Path $work 'other\mitcad.exe'
New-Item -ItemType Directory -Force (Split-Path $other) | Out-Null
Set-Content -Encoding ascii $other 'other'
$env:MITCAD_TEST_LINK_SCHEME = $name
$env:MITCAD_TEST_KEYCHAIN = 'off'
# Nothing reaches a service: the address answers nothing.
$env:MITCAD_CLOUD_SERVICE = 'http://127.0.0.1:9'
$env:MITCAD_TEST_STEP_MS = '100'

# The links given to another mitcad.exe.
function Set-OtherMitcad {
  Remove-Item -Recurse -Force $testKey -ErrorAction SilentlyContinue
  $command = "$classes\mitcad\shell\open\command"
  New-Item -Force $command | Out-Null
  Set-Item -Path $command -Value "`"$other`" -- `"%1`""
}

# Nothing takes the links.
function Clear-Mitcad {
  Remove-Item -Recurse -Force $testKey -ErrorAction SilentlyContinue
  New-Item -Force $classes | Out-Null
}

function Get-DefaultValue([string]$Key) {
  $item = Get-Item -Path $Key -ErrorAction SilentlyContinue
  if ($item) { return $item.GetValue('') }
  return $null
}

# This mitcad.exe's command, as the installer writes it, in the scratch key.
function Test-ThisMitcad([string]$What) {
  $expected = "`"$([IO.Path]::GetFullPath($script:UiApp))`" -- `"%1`""
  $command = Get-DefaultValue "$classes\mitcad\shell\open\command"
  if ($command -ne $expected) { Ui-Fail "${What}: the command is '$command', not '$expected'" }
  $protocol = Get-ItemProperty -Path "$classes\mitcad" -Name 'URL Protocol' -ErrorAction SilentlyContinue
  if ($null -eq $protocol) { Ui-Fail "${What}: no URL Protocol value" }
  if (-not ("$(Get-DefaultValue "$classes\mitcad\DefaultIcon")" -like '*mitcad.exe",0')) { Ui-Fail "${What}: no DefaultIcon" }
  Write-Host "ok   ${What}: this mitcad.exe opens the links"
}

function Wait-App([string]$What) {
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "$What timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) { Ui-Fail "$What failed (exit code $exitCode)" }
}

try {
  # 1. Another MitCad takes the links: the question, Don't ask again, Not
  # Now; Preferences registers this one.
  Set-OtherMitcad
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/link-scheme-ask.mitcad-ui'
  Ui-StartApp 'link-scheme-ask' @('--ui=qt', '--no-mcp')
  Wait-App 'the question and Preferences > Links'
  Ui-ExpectLog 'Links: scheme question: MitCad Cloud links open another MitCad. Open them in this one?' 'the question'
  Ui-ExpectLog 'Links: answer: not now' 'Not Now'
  Ui-ExpectLog 'Links: registered' 'Make This MitCad Open Links registered'
  Ui-ExpectLog 'TestDriver: done' 'the first start'
  Ui-StopApp
  Test-ThisMitcad 'Make This MitCad Open Links'

  # 2. Don't ask again kept over a restart.
  Set-OtherMitcad
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/link-scheme-kept.mitcad-ui'
  Ui-StartApp 'link-scheme-kept' @('--ui=qt', '--no-mcp')
  Wait-App "Don't ask again kept"
  Ui-ExpectLog "Links: not asking (don't ask again)" "Don't ask again kept"
  Ui-ExpectLog 'TestDriver: done' 'the second start'
  Ui-StopApp
  if (-not "$(Get-DefaultValue "$classes\mitcad\shell\open\command")".Contains($other)) { Ui-Fail 'the second start registered' }

  # 3. Nothing takes the links: the question, Register.
  Clear-Mitcad
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/link-scheme-register.mitcad-ui'
  Ui-StartApp 'link-scheme-register' @('--ui=qt', '--no-mcp')
  Wait-App 'Register'
  Ui-ExpectLog 'Links: scheme question: Let MitCad open MitCad Cloud links from web pages?' 'the question'
  Ui-ExpectLog 'Links: registered' 'Register registered'
  Ui-ExpectLog 'TestDriver: done' 'the third start'
  Ui-StopApp
  Test-ThisMitcad 'Register'

  # 4. MitCad Cloud off: nothing asked.
  Set-OtherMitcad
  $env:MITCAD_TEST_CLOUD_ENABLED = '0'
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/link-scheme-cloud-off.mitcad-ui'
  Ui-StartApp 'link-scheme-cloud-off' @('--ui=qt', '--no-mcp')
  Wait-App 'MitCad Cloud off'
  Ui-ExpectLog 'Links: not asking (MitCad Cloud is off)' 'MitCad Cloud off asks nothing'
  Ui-ExpectLog 'TestDriver: done' 'the fourth start'
  Ui-StopApp
  if (-not "$(Get-DefaultValue "$classes\mitcad\shell\open\command")".Contains($other)) { Ui-Fail 'MitCad Cloud off registered' }

  # 5. A later start hands its link to the running MitCad and ends.
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/link-handover.mitcad-ui'
  Ui-StartApp 'link-handover' @('--ui=qt', '--no-mcp')
  Ui-ExpectLog 'Links: listening for the links of later starts' 'the running MitCad listens' 60
  # The later start is no test script's.
  Remove-Item Env:MITCAD_TEST_INPUT
  $link = 'mitcad://cloud/open?project=0f8fad5b-d9cb-469f-a165-70867728950e'
  $secondLog = Join-Path $script:UiOut 'link-handover-second.log'
  $second = Start-Process -FilePath $script:UiApp -ArgumentList @('--', "`"$link`"") -PassThru `
    -RedirectStandardError $secondLog -RedirectStandardOutput (Join-Path $script:UiOut 'link-handover-second.out')
  # The handle kept from the start: without it PowerShell 5.1 gives no
  # exit code once the process has ended (mitcad#2455).
  $null = $second.Handle
  if (-not $second.WaitForExit(60000)) { Stop-Process -Id $second.Id -Force; Ui-Fail 'the later start did not end' }
  if ($second.ExitCode -ne 0) { Ui-Fail "the later start ended with $($second.ExitCode)" }
  if (-not "$(Get-Content -Raw $secondLog)".Contains('Links: forwarded to the running MitCad')) {
    Ui-Fail 'the later start did not hand its link over'
  }
  Write-Host 'ok   the later start handed its link over and ended'
  Wait-App 'the link of a later start'
  Ui-ExpectLog 'Cloud link from another start: ' 'the running MitCad took the link'
  Ui-ExpectLog 'TestDriver: done' 'the fifth start'
  Ui-StopApp
} finally {
  Remove-Item -Recurse -Force $testKey -ErrorAction SilentlyContinue
}
Write-Host 'PASS: links reaching this MitCad'
