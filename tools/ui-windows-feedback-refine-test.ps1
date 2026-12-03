# SPDX-License-Identifier: MIT
# check-all sources: app/report app/agent/ChatController.cpp app/agent/MainWindowChat.cpp app/MainWindowMcp.cpp
# check-all sources: app/framework/TestDriverAssistant.cpp tools/ui-scripts/feedback-refine.mitcad-ui
# Refine with AI in Help > Send Feedback (mitcad#2626) in the build VM, as
# tools/ui-feedback-refine-test.sh on Linux, by the shared steps
# tools/ui-scripts/feedback-refine.mitcad-ui: no chat agent, so no Refine
# with AI; the form does not block the window; live MCP's feedback_refine
# fills the form's summary and description (What, Why, How it would be used,
# Existing features, the user's own text kept) and its note shows; the kind
# Bug is refused; an edit takes the note away; the preview holds the
# filled text and "Pre-triaged by an AI agent"; nothing is sent.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-feedback-refine-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feedback-refine'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/feedback-refine.mitcad-ui'
Ui-StartApp 'feedback-refine' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the steps'
Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue

Ui-Finish 'UI Windows Refine with AI in Send Feedback test'
