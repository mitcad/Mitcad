# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files core/cloud core/ffi/src/cloud.rs tools/cli
# MitCad Cloud projects in the app (mitcad#1957) in the build VM, as
# tools/ui-cloud-mitcad-test.sh on Linux: the shared steps
# tools/ui-scripts/cloud-mitcad.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario journeys):
# sign in through the loopback address (curl.exe as the browser), Open from
# MitCad Cloud, Save uploads a version, someone else's edit lock in the
# band, Ask to Edit, Start Editing, Rights...
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cloud-mitcad-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-mitcad'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force (Join-Path $work 'shots') | Out-Null
$addressFile = Join-Path $work 'address'
$env:MITCAD_TEST_KEYCHAIN = 'off'
$env:MITCAD_TEST_CLOUD_ENABLED = '1' # on for the run (off by default, mitcad#2322)
$env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
$env:MITCAD_CLOUD_SHOTS = Join-Path $work 'shots'
$env:MITCAD_TEST_STEP_MS = '100'

# A fresh stand-in with the scenario, the app driven by the script.
function Run-Cloud([string]$Scenario, [string]$Script) {
  Remove-Item -Force -ErrorAction SilentlyContinue $addressFile
  $server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', $Scenario) `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work "server-$Scenario.log")
  try {
    for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
    if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
    $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
    $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
    Ui-StartApp "cloud-$Scenario" @('--ui=qt', '--no-mcp')
    $null = $script:UiProcess.Handle
    if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "the MitCad Cloud $Scenario steps timed out" }
    $exitCode = $script:UiProcess.ExitCode
    if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
      Ui-Fail "the MitCad Cloud $Scenario steps failed (exit code $exitCode)"
    }
  } finally {
    if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
  }
}

Run-Cloud 'journeys' 'cloud-mitcad.mitcad-ui'
Ui-ExpectLog 'Cloud: signed in as Ada Example' 'signed in through the loopback address'
Ui-ExpectLog 'Cloud: opened Gearbox, 3 files fetched, 0 without access' 'opened, the Restricted file hidden'
Ui-ExpectLog 'Cloud: preview written: .mitcad/preview.png (1200 x 900, ' 'the save wrote the project picture'
Ui-ExpectLog 'Cloud: upload: 2 sent, 0 held, done' 'the save uploaded with its picture'
Ui-ExpectLog 'Cloud band: Ben Example finished editing. [Start Editing]' 'the lock freed, told live'
Ui-ExpectLog 'TestDriver: done' 'the shared MitCad Cloud steps'
Ui-StopApp
Run-Cloud 'troubles' 'cloud-mitcad-troubles.mitcad-ui'
Ui-ExpectLog 'Cloud: upload: 0 sent, 0 held, network' 'an offline save waits'
Ui-ExpectLog 'Cloud choice: keep_mine' 'the lost race: Keep Mine'
Ui-ExpectLog "Cloud band: Could not upload: Example Machines's storage is full." 'the storage full in the band'
Ui-ExpectLog 'TestDriver: done' 'the MitCad Cloud troubles'
Ui-StopApp
Write-Host 'PASS: MitCad Cloud projects'
