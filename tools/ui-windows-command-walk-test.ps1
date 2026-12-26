# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp app/framework/WalkSettle.hpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# The command walk (mitcad#1473; a command smoke test since mitcad#2793, in
# place of the language walks): the menus, the Browser's rows and every
# command opened and closed again, in the tests' language (English) without
# the log of untranslated texts. It fails on a command that crashes MitCad,
# leaves something open or cannot be closed. The shared script is also run
# by tools/ui-command-walk.sh on Linux. Every translation lookup MitCad
# makes is recorded (mitcad#2755, MITCAD_RECORD_LOOKUPS) and written, sorted,
# to lookups.tsv beside the walk's log; the list the lookup check reads,
# app/translations/lookups.tsv, is the Linux walk's (docs/translations.md,
# "The lookup check").
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-command-walk'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/command-walk.mitcad-ui'
$recorded = Join-Path $script:UiOut 'lookups-recorded.tsv'
$env:MITCAD_RECORD_LOOKUPS = $recorded
Ui-StartApp 'walk' @('--ui=qt', '--no-mcp')
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(1800000)) { Ui-Fail 'the command walk timed out' }
if ($script:UiProcess.ExitCode -ne 0) {
  Ui-Fail "the command walk failed (exit code $($script:UiProcess.ExitCode))"
}
Ui-ExpectLog 'TestDriver: done' 'the steps of command-walk'

$lines = @(Ui-LogLines)
$commands = @($lines | Where-Object { $_ -cmatch '^Walk: [1-9][0-9]* commands$' })
if ($commands.Count -eq 0) { Ui-Fail 'no command was walked' }
$lines | Where-Object { $_ -cmatch '^Walk: [0-9]+ (menus|rows|commands)$' } |
  ForEach-Object { Write-Host "     $_" }

# The translation lookups (mitcad#2755), sorted as the Linux walk sorts them.
if (-not (Test-Path -LiteralPath $recorded) -or (Get-Item -LiteralPath $recorded).Length -eq 0) {
  Ui-Fail "the walk recorded no translation lookup ($recorded)"
}
$utf8 = New-Object System.Text.UTF8Encoding $false
$sorted = New-Object 'System.Collections.Generic.SortedSet[string]' ([System.StringComparer]::Ordinal)
foreach ($line in [System.IO.File]::ReadAllLines($recorded, $utf8)) {
  if ($line.Length -gt 0) { $null = $sorted.Add($line) }
}
$lookups = Join-Path $script:UiOut 'lookups.tsv'
[System.IO.File]::WriteAllLines($lookups, [string[]]@($sorted), $utf8)
Write-Host "     $($sorted.Count) translation lookups recorded: $lookups"

Ui-StopApp
Write-Host 'PASS: command walk'
