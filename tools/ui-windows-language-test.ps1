# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Language.cpp app/framework/Language.hpp app/framework/CommandSearch.cpp app/framework/Ribbon.cpp app/main.cpp app/view/ViewController.cpp app/translations cmake/Translations.cmake tools/translations
# check-all sources: tools/ui-scripts
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessages.hpp app/framework/ModelMessageTemplates.cpp
# The interface language (mitcad#1460) in the build VM, as in
# tools/ui-language-test.sh on Linux. Start in English by default, verify
# --language en overrides a saved Finnish preference, and check the Finnish
# preferences workflow. Start once in each other registered interface
# language and run its shared script. The test build's pseudo-language
# checks the ribbon for clipped captions.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-language-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-language'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape' # closes the Preferences dialog unchanged
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini -ErrorAction SilentlyContinue)

# One start of MitCad with the steps of tools\ui-scripts\<Script>.mitcad-ui;
# the app ends with them.
function Run-Language([string]$Name, [string]$Script, [string[]]$Arguments) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  if (-not (Test-Path -LiteralPath $env:MITCAD_TEST_INPUT -PathType Leaf)) {
    Ui-Fail "${Name}: missing language test script $Script.mitcad-ui"
  }
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp') + $Arguments)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps of $Script"
  Get-Content $script:UiLog | Where-Object { $_ -like '*Language: *' -or $_ -like '*Preferences: language *' } |
    ForEach-Object { Write-Host "     $_" }
  Ui-StopApp
}

$env:MITCAD_TEST_LANGUAGE_REASON = 'MITCAD_LANGUAGE'
Run-Language 'default' 'language-en' @()
# Ui-StartApp sets it (unlike the Linux library, which exports it when it is
# sourced), so it is checked after the first start.
if ($env:MITCAD_LANGUAGE -ne 'en') { Ui-Fail 'ui-windows-lib.ps1 does not set MITCAD_LANGUAGE=en' }
Write-Host 'ok   default: English, as every UI test starts'

Set-Content -Encoding ascii $ini ($baseIni + @('[interface]', 'language=fi'))
$env:MITCAD_TEST_LANGUAGE_REASON = '--language'
Run-Language 'en' 'language-en' @('--language=en')
Write-Host 'ok   en: --language en over a stored Finnish preference'

Run-Language 'fi' 'language-fi' @('--language=fi')
if (-not ((Get-Content $ini) -contains 'language=en')) { Ui-Fail 'fi: English is not saved as interface/language' }
Write-Host 'ok   fi: Finnish tabs, the command search by the English name, the preference saved'

$languages = Join-Path $PSScriptRoot '../app/translations/languages.txt'
foreach ($line in Get-Content -LiteralPath $languages) {
  if ($line -cmatch '^\s*([a-z]{2,3}(?:_[A-Z]{2})?)[ 	]+[0-9]+(?:[ 	]+#.*)?[ 	]*$') {
    $code = $Matches[1]
    if ($code -in @('en', 'fi')) { continue }
    Run-Language $code "language-$code" @("--language=$code")
  }
}

if (Test-Path (Join-Path (Split-Path $App) 'translations\mitcad_xx.qm')) {
  Run-Language 'pseudo' 'language-pseudo' @('--language=xx')
  Write-Host 'ok   pseudo: every text marked and longer, no group caption cut'
} else {
  Write-Host 'skip pseudo: no translations\mitcad_xx.qm beside mitcad.exe (not a test build)'
}
Write-Host 'PASS: interface language startup and ribbon, search and model-message checks'
