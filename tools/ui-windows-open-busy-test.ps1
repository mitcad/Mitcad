# SPDX-License-Identifier: MIT
# check-all sources: app/framework/WaitCursor.cpp app/framework/WaitCursor.hpp app/MainWindowJobs.cpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/framework/TestDriverModel.cpp tools/ui-scripts/open-busy.mitcad-ui
# An open is busy from the file chosen until the design is shown
# (mitcad#5211, MitCad Cloud report 2013 on Windows: the window went grey
# without a busy sign while a design was shown after its job), in the build
# VM, as tools/ui-open-busy-test.sh on Linux: the shared driver script
# tools/ui-scripts/open-busy.mitcad-ui, an open cancelled in its progress
# dialog, one of a file that is no design, one to the end. Afterwards, in
# the log: each open's "Wait cursor on: open <file> (depth 1)" comes before
# its job, the progress dialog's arrow within it, and its "Wait cursor off"
# after the cancel, before the failure is said, and after the design was
# shown ("Open <file>: <times>").
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-open-busy-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-open-busy'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

function Invoke-Cli([string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli $($Arguments -join ' '): $($output -join ' / ')" }
}

# In-Order "description" text...: each text is in the log, its first line
# after the line found for the text before it.
function In-Order([string]$Description, [string[]]$Texts) {
  $lines = @(Ui-LogLines)
  $at = 0
  foreach ($text in $Texts) {
    $found = -1
    for ($i = $at; $i -lt $lines.Count; $i++) {
      if ($lines[$i].Contains($text)) { $found = $i; break }
    }
    if ($found -lt 0) { Ui-Fail "${Description}: '$text' not in the log after the line before" }
    $at = $found + 1
  }
  Write-Host "ok   $Description"
}

Write-Host '--- plate.mitcad, gear.mitcad and broken.mitcad'
$design = Join-Path $work 'block.json'
Set-Content -Encoding ascii $design @'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 20, "height": 5, "operation": "new_body"}}
]
'@
foreach ($name in 'plate', 'gear') {
  Invoke-Cli @('run', $design, '--save', (Join-Path $work "$name.mitcad"))
}
[System.IO.File]::WriteAllText((Join-Path $work 'broken.mitcad'), '{"format": "mitcad", "version": 1,')
Write-Host 'ok   the designs are made'

# Forward slashes, as the app writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
# Each open's job takes over a second: its progress dialog shows.
$env:MITCAD_TEST_RECOMPUTE_DELAY_MS = '1500'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/open-busy.mitcad-ui'

Write-Host '--- Opens cancelled, failed and to the end'
Ui-StartApp 'open-busy' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not $script:UiProcess.HasExited) {
  if ($clock.ElapsedMilliseconds -gt 180000) { Ui-Fail 'the driver timed out' }
  Start-Sleep -Milliseconds 200
}
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the steps'

Write-Host "--- The order of each open's lines"
In-Order 'the cancelled open busy from its start to its cancel' @(
  'Wait cursor on: open gear.mitcad (depth 1)', 'Computing gear.mitcad started',
  'Wait cursor yields to a dialog: ', 'Wait cursor back after a dialog (depth 1)', 'Opening gear.mitcad cancelled',
  'Wait cursor off: open gear.mitcad (depth 1)')
In-Order "the failed open's cursor off before its failure is said" @(
  'Wait cursor on: open broken.mitcad (depth 1)', 'Wait cursor off: open broken.mitcad (depth 1)',
  'Could not open ')
In-Order 'the open busy until the design is shown' @(
  'Wait cursor on: open plate.mitcad (depth 1)', 'Computing plate.mitcad started',
  'Wait cursor yields to a dialog: ', 'Wait cursor back after a dialog (depth 1)',
  'Open plate.mitcad: ', "Opened $($env:MITCAD_TEST_WORK)/plate.mitcad",
  'Wait cursor off: open plate.mitcad (depth 1)')
$left = @(Ui-LogLines | Where-Object { $_.StartsWith('Wait cursor left on after') })
if ($left.Count -gt 0) { Ui-Fail $left[0] }
Write-Host 'ok   no wait cursor left on'

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_TEST_RECOMPUTE_DELAY_MS -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows open busy test'
