# SPDX-License-Identifier: MIT
# Windows UI test for the build VM: the window's frame, the theme's switch and
# Component Colors, on the demo block (tools/ui-windows-shots-lib.ps1 says how
# mitcad.exe runs):
#   1. --demo: Mesa's renderer; the demo block is drawn with the body colours;
#      the Docked window got the Windows 11 frame (caption colour, Mica,
#      rounded corners) or skipped it on an older Windows, never refused, and
#      gets it again when the theme switches while it shows (mitcad#251).
#   2. The theme switched by the test driver, in one start in the Floating
#      layout. A hidden body's row (mitcad#1104): Body1 hidden by its light
#      bulb in the light theme (its name in TextHidden #4c525c), then
#      color-scheme dark after the row was styled: its name in the dark
#      theme's #d0d4da ("Browser row colours: ..."), the light one's again
#      after the switch back. A panel's error box (mitcad#1152), the body
#      shown again: Box on the XY plane with its length 0, its error box in
#      the light theme; after color-scheme dark the box's fill and text are
#      the dark theme's (the message widget's style sheet), the light ones'
#      again after the switch back.
#   3. View > Component Colors on, off and by its groupings.
# The parts that were in this test have tests of their own (each with its
# time limit): cube-projection, open-store, crash-reports, rendered-view and
# hide-above.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-shots-lib.ps1')

Write-Host '--- Demo block'
$log = Invoke-Mitcad 'demo' @('--demo', '--screenshot', (Join-Path $Out 'demo.png'))
if ($log -match 'OpenGL renderer: (.*)') { $renderer = $Matches[1].Trim() } else { $renderer = '' }
if ($renderer -like 'llvmpipe*') { Pass "OpenGL renderer: $renderer" }
else { Fail "OpenGL renderer is '$renderer', expected Mesa's llvmpipe" }
$null = Check-Shot 'demo'
# mitcad#251: the Docked window's Windows 11 frame through DWM when it
# shows, or skipped before Windows 11; never refused, also not while the
# window goes at the end. Then the other theme while the window shows: the
# frame is applied again in the new theme's colours.
$applied = '^Window frame: (Windows 11 caption colour, Mica, rounded corners|skipped \(Windows build [0-9]+\))$'
function Frame-Lines([string]$Log) {
  return @($Log -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -like 'Window frame: *' })
}
# @(...) at every assignment: PowerShell returns a one-line array as the
# line itself, whose [0] is its first character.
$frames = @(Frame-Lines $log)
if ($frames.Count -ge 1 -and $frames[0] -match $applied) { Pass "when the window shows: $($frames[0])" }
else { Fail "the window frame was not applied when the window showed: '$($frames -join ' | ')'" }
$refused = @($frames | Where-Object { $_ -notmatch $applied })
if ($refused.Count -eq 0) { Pass 'the window frame was never refused' }
else { Fail "the window frame was refused: '$($refused -join ' | ')'" }
$theme = if ($log -match 'Window style: dark,') { 'light' } else { 'dark' }
$log = Invoke-Mitcad "frame-$theme" @('--demo', '--screenshot', (Join-Path $Out "frame-$theme.png")) @{
  'MITCAD_TEST_COLOR_SCHEME' = $theme }
$lines = @($log -split "`r?`n" | ForEach-Object { $_.Trim() })
$switched = [Array]::IndexOf($lines, ($lines | Where-Object { $_ -like "Window style: $theme,*" } | Select-Object -First 1))
$after = @(if ($switched -ge 0) { $lines[$switched..($lines.Count - 1)] | Where-Object { $_ -like 'Window frame: *' } })
if ($switched -lt 0) { Fail "the window's style did not turn $theme (MITCAD_TEST_COLOR_SCHEME)" }
elseif ($after.Count -ge 1 -and $after[0] -match $applied) { Pass "after the switch to ${theme}: $($after[0])" }
else { Fail "the window frame was not applied again after the switch to ${theme}: '$($after -join ' | ')'" }
$refused = @(Frame-Lines $log | Where-Object { $_ -notmatch $applied })
if ($refused.Count -eq 0) { Pass "the window frame was never refused ($theme)" }
else { Fail "the window frame was refused ($theme): '$($refused -join ' | ')'" }

Write-Host "--- The theme switched: a hidden body's row (mitcad#1104), a panel's error box (mitcad#1152)"
# Light first (the session's scheme may be either), Body1 hidden by its
# light bulb, then dark and light again after its row was styled; Body1
# shown again.
# Then Box placed on the XY plane by its row in the browser, its length 0:
# the panel's error box in the light theme (#b00020 on #fbe3e3); after the
# switch to dark the dark theme's box (#ff9c9c on #4a2025), not the light
# fill under the dark text; the light one's again after a switch back. (The
# box logs nothing when it is styled again: the sleeps before its checks.)
$themeScript = Join-Path $Out 'theme.script'
@'
expect-ever 'Browser eye Root/Bodies/Body1 at' 30
color-scheme light
expect-ever 'Browser row colours: light, ' 30
sleep 500
mark
click-logged 'Browser eye Root/Bodies/Body1 at'
expect-log 'Browser row colours: light, hidden #4c525c: [^;]*Root/Bodies/Body1' 10
mark
color-scheme dark
expect-log 'Browser row colours: dark, hidden #d0d4da: [^;]*Root/Bodies/Body1' 10
mark
color-scheme light
expect-log 'Browser row colours: light, hidden #4c525c: [^;]*Root/Bodies/Body1' 10
mark
click-logged 'Browser eye Root/Bodies/Body1 at'
expect-log 'Browser row colours: light, ' 10
wait-idle
expect-ever 'Browser arrow Root/Origin at' 30
expect-ever 'Timeline colours: light, ' 30
mark
command solid.box
expect-log 'Command Box started' 30
click-logged '^Browser arrow Root/Origin at '
wait-idle 60
expect-log '^Browser Root/Origin/XY at ' 10
mark
click-logged '^Browser Root/Origin/XY at '
expect-log 'Place Box: face plane xy, ' 30
mark
type-in '^Panel Box input length at ' 0
expect-log '^Panel Box message box: error: ' 30
wait-idle
expect-widget-property commandMessage styleSheet 'QTextEdit { color: #b00020; background: #fbe3e3; border-radius: 6px; padding: 5px 6px; }'
mark
color-scheme dark
expect-log 'Timeline colours: dark, ' 10
wait-idle
sleep 1000
expect-widget-property commandMessage styleSheet 'QTextEdit { color: #ff9c9c; background: #4a2025; border-radius: 6px; padding: 5px 6px; }'
mark
color-scheme light
expect-log 'Timeline colours: light, ' 10
wait-idle
sleep 1000
expect-widget-property commandMessage styleSheet 'QTextEdit { color: #b00020; background: #fbe3e3; border-radius: 6px; padding: 5px 6px; }'
'@ | Set-Content -Encoding ascii $themeScript
$log = Invoke-Mitcad 'theme' @('--chrome=floating', '--demo') @{ 'MITCAD_TEST_INPUT' = $themeScript }
$rowColours = @($log -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -like 'Browser row colours: *' })
$rowColours | Select-Object -Last 4 | ForEach-Object { Write-Host "     $_" }
@($log -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -like 'TestDriver: *' }) |
  Select-Object -Last 3 | ForEach-Object { Write-Host "     $_" }
Expect-Log $log 'Browser row colours: dark, hidden #d0d4da: [^;\r\n]*Root/Bodies/Body1' `
  "Hidden row: Body1's name in the dark theme's TextHidden after the switch"
Expect-Log $log 'Panel Box message box: error: ' 'Error box: the panel shows its error in the box'
Expect-Log $log 'TestDriver: done' "Theme: the hidden row's name, the error box's fill and text follow the switches to dark and back"

Write-Host '--- Component colors and appearance restoration'
$colorScript = Join-Path $Out 'component-colors.script'
@"
command view.component_colors
expect-log 'Component colors on'
screenshot-view '$((Join-Path $Out 'component-colors.png') -replace "'", "''")'
command view.component_colors
expect-log 'Component colors off'
screenshot-view '$((Join-Path $Out 'component-restored.png') -replace "'", "''")'
mark
menu 'View/Component Colors/For Each Occurrence'
expect-log '^Component colors on \(by occurrence\)$'
mark
menu 'View/Component Colors/Component Colors'
expect-log '^Component colors off$'
mark
menu 'View/Component Colors/For Each Component'
expect-log '^Component colors on \(by component\)$'
mark
command view.component_colors
expect-log '^Component colors off$'
"@ | Set-Content -Encoding ascii $colorScript
$log = Invoke-Mitcad 'component-colors' @('--demo') @{ 'MITCAD_TEST_INPUT' = $colorScript }
Expect-Log $log 'TestDriver: done' 'Component colors: the script ran'
# View > Component Colors as a submenu (mitcad#5523): its toggle and a
# grouping, which turns Component Colors on.
Expect-Log $log 'Component colors on \(by occurrence\)' 'Component colors: For Each Occurrence turns it on'
$coloredPath = Join-Path $Out 'component-colors.png'
if (Test-Path $coloredPath) {
  $colored = [Shot]::Analyze($coloredPath)
  if ($colored.Shades | Where-Object { $_.R -gt $_.B + 40 }) {
    Pass 'Component colors: root component drawn in its identification color'
  } else { Fail 'Component colors: no identification color in the view' }
} else { Fail 'Component colors: no screenshot' }
$null = Check-Shot 'component-restored'

Finish-Shots 'UI Windows test'
