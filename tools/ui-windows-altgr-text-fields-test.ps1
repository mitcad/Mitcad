# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TextFieldKeys.cpp app/framework/TextFieldKeys.hpp app/platform/windows/KeyboardLayoutWindows.cpp
# check-all sources: tools/ui-scripts/altgr-text-fields.mitcad-ui tools/ui-scripts/altgr-text-fields.json tools/cli
# AltGr's characters in text fields (mitcad#5457) on Windows, which reports
# AltGr as Ctrl+Alt: with the system's German layout AltGr+E is the euro
# sign and Quick Snapshot's Ctrl+Alt+E. The shared steps
# tools/ui-scripts/altgr-text-fields.mitcad-ui (also run on Linux) type it
# into a panel's value field, a sketch text, a parameter's comment and the
# command search: each takes the character and no snapshot is written; then
# Ctrl+Alt+E in the 3D view writes altgr_001.png and, added here, AltGr+E
# itself there writes altgr_002.png.
#
# Where the window station has keyboard layouts the keys are posted with the
# German layout active and AltGr held in the thread's key state, so Windows
# and Qt make the event; in session 0 the driver sends the key as E with
# Ctrl and Alt and the euro sign as its text, read from the layout's file
# (platform/windows/KeyboardLayoutWindows.cpp).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-altgr-text-fields-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-altgr-text-fields'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# The pictures of an earlier run: the numbers would go on after them.
$first = Join-Path $work 'altgr_001.png'
$second = Join-Path $work 'altgr_002.png'
Remove-Item -Force $first, $second -ErrorAction SilentlyContinue
$design = Join-Path $work 'altgr.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/altgr-text-fields.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# The shared steps, then AltGr+E with the 3D view focused. Read and written
# as UTF-8 without a byte order mark: the steps hold the euro sign.
$utf8 = New-Object System.Text.UTF8Encoding $false
$steps = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ui-scripts/altgr-text-fields.mitcad-ui'), $utf8) -replace "`r`n", "`n"
$steps += @'
wait-idle
focus-widget modelView
mark
key-layout de altgr+e
wait-log '^Quick snapshot saved .*altgr_002[.]png: ' 60
expect-files "${MITCAD_TEST_WORK}" 'altgr_*.png' 2
expect-never 'TestDriver: FAIL'
'@ -replace "`r`n", "`n"
$workflow = Join-Path $script:UiOut 'altgr-text-fields.mitcad-ui'
[IO.File]::WriteAllText($workflow, "$steps`n", $utf8)
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = $workflow
Ui-StartApp 'altgr-text-fields' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail 'the AltGr driver timed out' }
$exitCode = $script:UiProcess.ExitCode
# What Windows and Qt gave for the keys, for the person who reads a failure.
foreach ($line in @(Ui-LogLines | Where-Object { $_ -match '^(Key layout |Key press: .* with ctrl\+alt|Text field keeps |Quick snapshot )' })) {
  Write-Host ('record (Windows) ' + ($line -replace '[^\x20-\x7E]', '?'))
}
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the AltGr driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Text field keeps a character typed with AltGr: input_length' "AltGr+E typed in a panel's value field"
Ui-ExpectLog 'Text field keeps a character typed with AltGr: commandSearchInput' 'AltGr+E typed in the command search'
Ui-ExpectLog 'TestDriver: done' 'the euro sign in every text field, Quick Snapshot only in the 3D view'
foreach ($file in @($first, $second)) {
  if (-not (Test-Path $file)) { Ui-Fail "$file was not written" }
}
Ui-StopApp
Write-Host 'PASS: AltGr characters in text fields'
