# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/MainWindow.cpp app/main.cpp app/files/MainWindowAutosave.cpp tools/cli
# check-all sources: app/files/Autosave.cpp app/files/RecoveryFiles.cpp app/framework/HangWatchdog.cpp
# The window stops answering after the 3D view was lost (mitcad#5863) in the
# build VM, as tools/ui-gl-reset-lost-hang-test.sh on Linux: the shared
# input script (tools/ui-scripts/gl-reset-lost-hang.mitcad-ui) loses the
# view, changes the design once more and freezes the UI thread. The hang
# watchdog writes the recovery copy with the last change, then shows the
# system's message box, which names the copies; with a recovery folder that
# cannot be made it names none.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-gl-reset-lost-hang-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-gl-reset-lost-hang'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$design = Join-Path $script:UiOut 'design.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/gl-failure.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/gl-reset-lost-hang.mitcad-ui'
# Above a slow step of a software renderer, well below the freeze.
$env:MITCAD_HANG_WATCHDOG_MS = '3000'
$env:MITCAD_HANG_DUMP = '0'
$env:MITCAD_TEST_GL_RESET = $null
$env:MITCAD_TEST_GL_FAILURE = $null
$told = '(?m)^Graphics failure told in a system message box, as the window does not answer: .*start it again\.'

# The script to its end (kill) with that recovery folder.
function Run-Hang([string]$Name, [string]$Autosave) {
  $work = Join-Path $script:UiOut $Name
  New-Item -ItemType Directory -Force $work | Out-Null
  Copy-Item $design (Join-Path $work 'first.mitcad') -Force
  $env:MITCAD_TEST_WORK = $work
  # The library gives this folder to the app as MITCAD_AUTOSAVE_DIR: a value
  # set here would be written over (mitcad#6347).
  $script:UiAutosave = $Autosave
  Ui-StartApp "gl-reset-lost-hang-$Name" @('--ui=qt', '--no-mcp', '--chrome=floating', '--open', (Join-Path $work 'first.mitcad'))
  if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail "${Name}: the driver timed out" }
  if ((Ui-CountLog '(?m)^TestDriver: FAIL') -gt 0) { Ui-Fail "${Name}: a step failed" }
}

Write-Host '--- The copies can be written'
# A folder of this run's own: an earlier run's copies stay where they are.
$autosave = Join-Path $script:UiOut ('autosave-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $autosave | Out-Null
Run-Hang 'copies' $autosave
$log = "$(Ui-LogText)"
$copy = [regex]::Match($log, '(?m)^Recovery copy of first\.mitcad written from its last finished state: \d+ bytes to ')
$message = [regex]::Match($log, $told + ' It offers the recovery copies of your designs\.\r?$')
if (-not $copy.Success) { Ui-Fail 'the hang wrote no recovery copy' }
if (-not $message.Success) { Ui-Fail 'the message does not name the recovery copies' }
if ($copy.Index -gt $message.Index) { Ui-Fail 'the message came before the recovery copy' }
$records = @(Get-ChildItem -Path $autosave -Filter '*.json' -File)
if ($records.Count -ne 1) { Ui-Fail "not one recovery record: $($records.Count)" }
$about = Get-Content -Raw -Encoding UTF8 $records[0].FullName | ConvertFrom-Json
$held = Get-Content -Raw -Encoding UTF8 (Join-Path $autosave $about.project) | ConvertFrom-Json
$names = @($held.parameters | ForEach-Object { $_.name })
if ($names -notcontains 'beforeLoss' -or $names -notcontains 'afterLoss') {
  Ui-Fail "the recovery copy does not hold the last change: $($names -join ', ')"
}
Write-Host 'ok   the recovery copy of the hang holds the last change, and the message names it'

Write-Host '--- The recovery folder cannot be made'
$file = Join-Path $script:UiOut 'no-folder'
Set-Content -Path $file -Value '' -Encoding ASCII
$noFolder = Join-Path $file 'autosave'
Run-Hang 'none' $noFolder
# The app ran with that folder and could not make it.
if (-not (Ui-LogLines | Where-Object { $_.StartsWith('Autosave every ') -and
                                       $_.Replace('/', '\').TrimEnd().EndsWith(" s to $noFolder", [StringComparison]::OrdinalIgnoreCase) })) {
  Ui-Fail "the app did not run with the recovery folder that cannot be made ($noFolder)"
}
if (Test-Path $noFolder) { Ui-Fail 'the recovery folder that cannot be made was made' }
if ((Ui-CountLog ($told + '\r?$')) -ne 1) { Ui-Fail 'the message names copies that were not written' }
if ((Ui-CountLog '(?m)^Recovery copy of .* written') -ne 0) { Ui-Fail 'a copy was written' }
Write-Host 'ok   no copy: the message names none'
Ui-StopApp
Write-Host 'PASS: a hang after the 3D view was lost leaves the recovery copies'
