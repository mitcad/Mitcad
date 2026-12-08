# SPDX-License-Identifier: MIT
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cloud-busy-actions'),
  [string]$QtBin = ''
)
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cloud-busy-actions.mitcad-ui'
$env:MITCAD_TEST_CLOUD_ENABLED = '0'
$env:MITCAD_TEST_KEYCHAIN = 'off'
try {
  Ui-StartApp 'cloud-busy-actions' @('--ui=qt', '--no-recovery', '--no-mcp', '--no-native-dialogs')
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(60000)) { Ui-Fail 'Cloud command refresh driver timed out' }
  if ($script:UiProcess.ExitCode -ne 0) { Ui-Fail "Cloud command refresh driver exited with $($script:UiProcess.ExitCode)" }
  Ui-ExpectLog 'TestDriver: done' 'Cloud signals deferred command availability refresh'
} finally {
  Ui-StopApp
}
