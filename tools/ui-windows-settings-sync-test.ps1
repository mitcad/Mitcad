# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/view/ViewController.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp core/cloud core/ffi/src/cloud.rs tools/cli/cloud.cpp
# Settings sync (mitcad#1959) in the build VM, as
# tools/ui-settings-sync-test.sh on Linux: the shared steps
# tools/ui-scripts/settings-sync.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario sync), then
# a second start without stored settings, settings-sync-second.mitcad-ui
# with --scenario sync-second (mitcad#6355).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-settings-sync-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-settings-sync'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
$env:MITCAD_TEST_KEYCHAIN = 'off'
$env:MITCAD_TEST_CLOUD_ENABLED = '1'
$env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
$env:MITCAD_CLOUD_SHOTS = Join-Path $work 'shots'
$env:MITCAD_TEST_STEP_MS = '50'
# Run-Steps scenario script name what [-DefaultChrome]: the stand-in with
# the scenario, and the application with the script to its end.
function Run-Steps([string]$Scenario, [string]$Script, [string]$Name, [string]$What, [switch]$DefaultChrome) {
  $addressFile = Join-Path $work "address-$Scenario-$PID"
  $server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', $Scenario) `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work "server-$Scenario.log")
  try {
    for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
    if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
    $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
    $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
    Ui-StartApp $Name @('--ui=qt', '--no-mcp') -DefaultChrome:$DefaultChrome
    $null = $script:UiProcess.Handle
    if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail "$What timed out" }
    $exitCode = $script:UiProcess.ExitCode
    if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
      Ui-Fail "$What failed (exit code $exitCode)"
    }
  } finally {
    if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
  }
  Ui-ExpectLog 'TestDriver: done' $What
  Ui-StopApp
}
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape'
Run-Steps 'sync' 'settings-sync.mitcad-ui' 'settings-sync' 'the settings sync steps'
# Another computer: a settings folder and application data of its own,
# where sync was never on, and no stored setting (in the default layout,
# as the Docked one of the tests stores its toolbar labels).
$script:UiSettings = Join-Path $script:UiOut 'settings-second'
Remove-Item -Recurse -Force $script:UiSettings -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $script:UiSettings | Out-Null
Run-Steps 'sync-second' 'settings-sync-second.mitcad-ui' 'settings-sync-second' 'the steps of a computer that takes a profile' -DefaultChrome
Write-Host 'PASS: settings sync'
