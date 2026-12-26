# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/view/ShortcutOverview.cpp app/view/ViewController.cpp app/build/ListPages.cpp tools/cli
# check-all sources: app/framework/ShortcutSequenceWait.cpp tools/ui-scripts/shortcut-sequences-wait.mitcad-ui app/framework/KeyPosition.cpp
# check-all sources: tools/ui-scripts/key-layout-system.mitcad-ui app/platform/windows/KeyboardLayoutWindows.cpp
# Key sequences in Keyboard Shortcuts and the Keyboard and Mouse Overview's
# cheat sheet (mitcad#2095) in the build VM, as
# tools/ui-shortcut-sequences-test.sh on Linux: the shared steps
# tools/ui-scripts/shortcut-sequences.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/shortcut-sequences.json): G, L recorded
# for a command (ended by the pause, kept by Enter, the old key kept by Esc)
# and saved; G alone starts nothing in the 3D view, G then L starts it; the
# overview's Save as PDF... and Print... (to MITCAD_TEST_PRINT_PDF's file); E, X, C
# for another command makes OK say that E (Extrude) is its start. Then
# (mitcad#2900) tools/ui-scripts/shortcut-sequences-wait.mitcad-ui after a
# restart: with G, R and G, R, R saved for 2-Point Rectangle and 2-Point
# Rounded Rectangle, in a sketch the pause after G, R starts only the first
# and the third R only the second; a text field, another window or leaving
# the sketch gives started keys up; D (Sketch Dimension) and D, F (Sketch
# Fillet) the same way (mitcad#6711). mitcad#5001: with a Russian keyboard
# layout (key-russian) the same keys at their places, L (Line) at its place,
# and a text field types the layout's letter.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-shortcut-sequences-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-shortcut-sequences'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
# The files of an earlier run: the save dialog would ask to replace them.
$pdf = Join-Path $work 'MitCad keyboard shortcuts.pdf'
$printed = Join-Path $work 'printed.pdf'
Remove-Item -Force $pdf, $printed -ErrorAction SilentlyContinue
$design = Join-Path $work 'sequences.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/shortcut-sequences.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_PRINT_PDF = $printed
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/shortcut-sequences.mitcad-ui'
Ui-StartApp 'shortcut-sequences' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'Shortcut sequences driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "Shortcut sequences driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Keyboard Shortcuts recording ended by Enter' 'Enter ends a recording and keeps G, L'
Ui-ExpectLog 'Keyboard Shortcuts saved' 'G, L saved for Keyboard and Mouse Overview'
Ui-ExpectLog 'is the start of E, X, C (Keyboard and Mouse Overview)' 'OK names the prefix clash in words'
Ui-ExpectLog 'Shortcut overview PDF written: ' 'Save as PDF... wrote the file it offered'
foreach ($file in @($pdf, $printed)) {
  if (-not (Test-Path $file)) { Ui-Fail "$file was not written" }
  $head = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file), 0, 5)
  if ($head -ne '%PDF-') { Ui-Fail "$file is no PDF" }
}
Write-Host 'ok   the cheat sheet saved and printed as PDF'
Ui-ExpectLog 'Printed Keyboard and Mouse Overview: ' 'Print... printed the cheat sheet'
Ui-ExpectLog 'TestDriver: done' 'every step of the key sequences passed'
# A two-key shortcut that starts a three-key one (mitcad#2900) and a one-key
# one that starts a two-key one (mitcad#6711), after a restart with G, R,
# G, R, R and D, F saved by the first run.
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/shortcut-sequences-wait.mitcad-ui'
Ui-StartApp 'shortcut-sequences-wait' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the waiting sequence steps timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the waiting sequence steps failed (exit code $exitCode)"
}
Ui-ExpectLog 'Shortcut sequence after the pause: G, R' 'G, R and a pause start 2-Point Rectangle'
Ui-ExpectLog 'Shortcut sequence: G, R, R' 'G, R, R starts 2-Point Rounded Rectangle'
Ui-ExpectLog "Shortcut by the key's position: L" "a Russian layout's key at L's place starts Line"
Ui-ExpectLog 'Shortcut sequence after the pause: D' 'D and a pause start Sketch Dimension'
Ui-ExpectLog 'Shortcut sequence: D, F' 'D, F starts Sketch Fillet'
Ui-ExpectLog 'TestDriver: done' 'every step of the waiting sequences passed'
Ui-StopApp
# mitcad#5001 with the system's own Russian and Ukrainian layouts
# (tools/ui-scripts/key-layout-system.mitcad-ui, key-layout): the app
# loads the layouts, makes each the GUI thread's layout and posts each key
# as WM_KEYDOWN and WM_KEYUP with the US layout's scan code of its place
# and the layout's virtual key there, which Qt's event loop translates
# with that layout (platform/windows/KeyboardLayoutWindows.cpp). The key
# log's lines are the record of what Qt gives for the keys.
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/key-layout-system.mitcad-ui'
Ui-StartApp 'shortcut-sequences-layouts' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the system layout steps timed out' }
$exitCode = $script:UiProcess.ExitCode
foreach ($line in @(Ui-LogLines | Where-Object { $_ -match '^(Key layout |Key of another script: )' } | Sort-Object -Unique)) {
  Write-Host "record (Windows) $line"
}
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the system layout steps failed (exit code $exitCode)"
}
Ui-ExpectLog 'Key layout ru: the place of G (native scan code 34, native virtual key 71) ' "the Russian layout's G place: scan code 34, virtual key G"
Ui-ExpectLog 'Shortcut sequence: G, R, R' 'G, R, R with the system layouts'
Ui-ExpectLog 'Key layout ua: the place of S ' "the Ukrainian layout's letter at S's place"
Ui-ExpectLog 'TestDriver: done' 'every step of the system layout keys passed'
Ui-StopApp
Write-Host 'PASS: Shortcut sequences'
