# SPDX-License-Identifier: MIT
# check-all sources: app/report app/framework/TestDriverFiles.cpp tools/cli
# check-all sources: tools/ui-scripts/feedback-paste.mitcad-ui tools/ui-scripts/feedback-region.json
# Send Feedback: a picture pasted from the clipboard as the report's
# screenshot (mitcad#4354) on Windows: the shared input script
# tools/ui-scripts/feedback-paste.mitcad-ui as tools/ui-feedback-paste-test.sh
# runs it on Linux. Text on the clipboard: Paste Image disabled, Ctrl+V in
# the summary pastes the text; a picture on the clipboard pasted with Ctrl+V
# and with Paste Image, cropped, in the preview at the cropped size; Whole
# Picture undoes the crop, a lowered issue limit said in the preview.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feedback-paste'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
Set-Content -Path (Join-Path $work 'clip.txt') -Value 'Pasted words' -NoNewline -Encoding ascii
$design = Join-Path $work 'paste.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/feedback-region.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'feedback paste fixture creation failed' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/feedback-paste.mitcad-ui'
$env:MITCAD_TEST_STEP_MS = '100'
Ui-StartApp 'feedback-paste' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'feedback paste driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "feedback paste driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Feedback: picture pasted from the clipboard (320x200, the key)' 'Ctrl+V takes the picture'
Ui-ExpectLog 'Feedback: picture pasted from the clipboard (400x250, the button)' 'Paste Image takes the picture'
Ui-ExpectLog ', screenshot 400x250, design off' 'the whole pasted picture in the report'
Ui-ExpectLog 'TestDriver: done' 'Send Feedback with a pasted picture'
Ui-StopApp
Write-Host 'PASS: feedback paste'
