# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/CMakeLists.txt app/report/ReportCenter.cpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/user-guide.mitcad-ui
# check-all sources: app/files/StartPage.cpp app/files/StartResources.cpp app/MainWindowStart.cpp
# check-all sources: app/framework/UserGuide.hpp tools/ui-scripts/user-guide-ko.mitcad-ui
# The User Guide (mitcad#1032, mitcad#6129) in the build VM, through the
# test driver with the scripts of tools/ui-user-guide-test.sh: User Guide
# in the Start page's Resources, the entry in the menu bar's Help menu and
# the command by its id each would open the guide's start on GitHub, at the
# release's tag or main (MITCAD_TEST_LOG_URLS=1: logged, not opened).
# Floating in English: docs/user-guide.md; Docked in Korean:
# docs/user-guide.ko.md.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-user-guide-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-user-guide'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_LOG_URLS = '1'
# The Start tab at launch.
$env:MITCAD_START_PAGE = '1'

foreach ($run in @(@('floating', 'en', 'user-guide.mitcad-ui', 'user-guide.md'),
                   @('docked', 'ko', 'user-guide-ko.mitcad-ui', 'user-guide.ko.md'))) {
  $chrome, $language, $steps, $file = $run
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$steps"
  $guide = '(?m)Open URL \(test, not opened\): https://github\.com/mitcad/Mitcad/blob/(main|v[0-9]+\.[0-9]+\.[0-9]+)/docs/' +
    [regex]::Escape($file) + '\r?$'
  Ui-StartApp "user-guide-$chrome" @('--no-mcp', "--chrome=$chrome", "--language=$language")
  # The script ends with `stay`: done, or a failed step ends the app.
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if ((Ui-CountLog 'TestDriver: (done|FAIL)') -gt 0 -or $script:UiProcess.HasExited) { break }
    Start-Sleep -Milliseconds 200
  } while ($clock.ElapsedMilliseconds -lt 60000)
  if ((Ui-CountLog 'TestDriver: done') -eq 0) {
    Ui-Fail "the test script failed (${chrome}, ${language}): $(Ui-LastLineWith 'TestDriver: FAIL')"
  }
  $opened = Ui-CountLog $guide
  $all = Ui-CountLog 'Open URL \(test, not opened\): '
  if ($opened -ne 3 -or $all -ne 3) {
    Ui-Fail "${chrome}, ${language}: $opened of $all opened addresses are the guide's, not 3 of 3"
  }
  Write-Host "ok   ${chrome}, ${language}: the Start page, Help > User Guide and the command opened $file"
  Ui-StopApp
}
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:MITCAD_START_PAGE -ErrorAction SilentlyContinue
Write-Host 'PASS: user guide'
