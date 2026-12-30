# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Language.cpp app/framework/Language.hpp app/framework/CommandSearch.cpp app/framework/Ribbon.cpp app/main.cpp app/view/ViewController.cpp app/translations cmake/Translations.cmake tools/translations
# check-all sources: app/framework/TestDriverWalk.cpp app/files/MainWindowFiles.cpp
# check-all sources: tools/ui-scripts
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessages.hpp app/framework/ModelMessageTemplates.cpp
# The interface language (mitcad#1460) in the build VM, as in
# tools/ui-language-test.sh, tools/ui-language-<code>-test.sh and
# tools/ui-language-lib.sh on Linux.
#
# Without -Language (app.ui-windows-language): English by default,
# --language en over a saved Finnish preference, Finnish with its
# preferences workflow and its start checks, and the test build's
# pseudo-language, which checks the ribbon for clipped captions.
#
# With -Language <code> (app.ui-windows-language-<code>, German and Japanese;
# any other registered language by hand): one start of MitCad in the language runs the start's
# steps (ui-scripts/language-start.mitcad-ui, mitcad#2793: every menu filled,
# Qt's own file dialog opened with its labels from Qt's catalogue of the
# language) and then the language's own (ui-scripts/language-<code>.mitcad-ui:
# the tabs, the command search, the language choice, a model message). The
# layout is the one the script's "# Layouts:" line names: "Floating" (the
# default layout, the toolbar's labels under the icons, where captions have
# the least room); "Docked and Floating", the Docked layout with icons only
# and then the language's own steps once more in the Floating one; without
# the line, Docked.
# The commands are walked once, in English
# (tools/ui-windows-command-walk-test.ps1).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-language-test.ps1 -App build\dev\mitcad.exe [-Language code] [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Language = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-language'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

if ($Language -and ($Language -cnotmatch '^[a-z]{2,3}(?:_[A-Z]{2})?$' -or $Language -in @('en', 'fi'))) {
  Ui-Fail 'pass a translated interface language as -Language; English and Finnish run without it'
}

Ui-Init $App $Out $QtBin @{}
# The Linux tests' pacing (tools/ui-language-lib.sh, mitcad#5990): the steps
# wait for the app's own signals (wait-idle, wait-log, expects).
$env:MITCAD_TEST_STEP_MS = '10'
$env:MITCAD_TEST_SETTLE_MS = '60'
$env:MITCAD_TEST_PREFERENCES_DONE = 'Escape' # closes the Preferences dialog unchanged
$ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
$baseIni = @(Get-Content $ini -ErrorAction SilentlyContinue)

# Script-File name: tools\ui-scripts\<name>.mitcad-ui, which must be there.
function Script-File([string]$Script) {
  $file = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Ui-Fail "missing language test script $Script.mitcad-ui" }
  return $file
}

# One start of MitCad with the steps of the script file; the app ends with
# them. Its log stays $script:UiLog.
function Run-Language([string]$Name, [string]$File, [string[]]$Arguments) {
  $env:MITCAD_TEST_INPUT = $File
  Write-Host "--- $Name"
  Ui-StartApp $Name (@('--ui=qt', '--no-mcp') + $Arguments) -Docked
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Name}: the steps of $(Split-Path -Leaf $File)"
  Ui-LogLines | Where-Object { $_ -like '*Language: *' -or $_ -like '*Preferences: language *' } |
    ForEach-Object { Write-Host "     $_" }
  Ui-StopApp
}

# Check-Start code lines: what the start's steps logged (mitcad#2793), as
# ui_check_language_start in tools/ui-language-start-log.sh.
function Check-Start([string]$Code, [string[]]$Lines) {
  if ($Lines -cnotcontains "Language: $Code (--language)") {
    Ui-Fail "${Code}: MitCad did not start in the requested language"
  }
  $menus = @($Lines | Where-Object { $_ -cmatch '^Walk: [1-9][0-9]* menus$' })
  if ($menus.Count -eq 0) { Ui-Fail "${Code}: no menu was filled" }
  $menus | ForEach-Object { Write-Host "     $_" }

  # Qt owns the strings in these contexts (the same list as the Linux start
  # checks', tools/ui-language-start-log.sh). Its file-dialog labels below are
  # expected to be translated by Qt itself, as on Linux. The
  # keychain library's own messages (QtKeychain, contexts QKeychain::...) are
  # not MitCad's texts either (mitcad#3145). The model's messages are logged
  # as "Untranslated model message:", which this check does not count.
  $qtOwn = '^(Untranslated|Fallback): (QShortcut|QKeySequence|QFileDialog|QFileSystemModel|QAbstractFileIconProvider|QProgressBar|QGuiApplication|QPlatformTheme|QDialogButtonBox|QMessageBox|QLineEdit|QWidgetTextControl|QUnicodeControlCharacterMenu|QScrollBar|QColorDialog|QInputDialog|QSpinBox|QAbstractSpinBox|QCalendarWidget|QToolButton|QDockWidget|QMdiSubWindow|QTabBar|QComboBox|QErrorMessage|QSystemTrayIcon|QAccessibleButton|QAccessibleActionInterface|QPlainTextEdit|QTextControl|QMenuBar|QCocoaMenuBar|QKeychain::[A-Za-z]+): '
  $qtFileDialog = '^(Untranslated|Fallback): QFileDialog: (&?Look in:|Files of &?type:|File &?name:)'
  # A bundle of an integration branch (one other than dev and main) carries
  # MitCad's untranslated texts until its merge into dev (mitcad#1335): with
  # MITCAD_UNTRANSLATED_ALLOWED=1 its "Untranslated:" and "Fallback:" lines are
  # notes, as in the Linux start checks; Qt's contexts count as before.
  $allowed = $env:MITCAD_UNTRANSLATED_ALLOWED -eq '1'
  $where = ''
  $notes = New-Object System.Collections.Generic.List[string]
  $missing = @(foreach ($line in $Lines) {
    if ($line -cmatch '^(Walk: menu |TestDriver: line )') {
      $where = $line
    }
    if ($allowed -and $line -cmatch '^(Untranslated|Fallback): ' -and $line -cnotmatch $qtOwn) {
      $notes.Add("$line  ($where)")
    } elseif (($line -cmatch '^(Untranslated|Fallback): ' -and $line -cnotmatch $qtOwn) -or
        $line -cmatch $qtFileDialog) {
      "$line  ($where)"
    }
  })
  if ($notes.Count -gt 0) {
    $notes | Select-Object -First 20 | ForEach-Object { Write-Host "     note: $_" }
    if ($notes.Count -gt 20) { Write-Host "     note: $($notes.Count - 20) more such lines in the application's log" }
    Write-Host "     note: $($notes.Count) text(s) of MitCad untranslated, allowed on an integration line (MITCAD_UNTRANSLATED_ALLOWED=1)"
  }
  if ($missing.Count -gt 0) {
    # Also in a file of their own (mitcad#2753): the failure's end shows the
    # log's last lines, not these.
    $missingFile = Join-Path $script:UiOut 'untranslated.txt'
    [System.IO.File]::WriteAllLines($missingFile, [string[]]$missing, (New-Object System.Text.UTF8Encoding $false))
    Write-Host "     untranslated or found without context ($missingFile):"
    $missing | ForEach-Object { Write-Host "     $_" }
  }

  # Qt's own catalogue of the language (qtbase_<code>.qm beside MitCad,
  # cmake/Translations.cmake) translates Qt's texts, its file dialog's labels
  # among them (mitcad#2753): said by its cause, not as English labels.
  $qtCatalogue = @($Lines | Where-Object { $_ -clike "Language: Qt's catalogue qtbase_$Code.qm *" })
  $qtCatalogue | ForEach-Object { Write-Host "     $_" }
  if ($qtCatalogue.Count -gt 0 -and $qtCatalogue[0] -cnotlike '* loaded') {
    Ui-Fail "${Code}: Qt's own catalogue was not loaded: $($qtCatalogue[0])"
  }
  if ($missing.Count -gt 0) {
    Ui-Fail "${Code}: $($missing.Count) texts untranslated or found without context"
  }
  Write-Host "ok   ${Code}: started in the language, its menus and Qt's file dialog checked"
}

# Run-LanguageStart code [arguments]: one start in the language with the
# start's steps and the language's own after them (mitcad#6038), as
# ui_language_start_run in tools/ui-language-lib.sh. The log up to the
# language's own first step is the start's and is checked as such.
function Run-LanguageStart([string]$Code, [string[]]$Arguments = @()) {
  $utf8 = New-Object System.Text.UTF8Encoding $false
  $start = [string[]]@([System.IO.File]::ReadAllLines((Script-File 'language-start'), $utf8))
  $own = [string[]]@([System.IO.File]::ReadAllLines((Script-File "language-$Code"), $utf8))
  $steps = Join-Path $script:UiOut "language-$Code-with-start.mitcad-ui"
  [System.IO.File]::WriteAllLines($steps, [string[]]($start + @('') + $own), $utf8)
  # The driver logs each step as "TestDriver: line <n>: ..."; the lines of
  # the language's own script come after the start's and the empty line.
  $last = $start.Count + 1
  $env:MITCAD_LOG_UNTRANSLATED = '1'
  Run-Language $Code $steps (@("--language=$Code") + $Arguments)
  Remove-Item Env:MITCAD_LOG_UNTRANSLATED
  $ran = $false
  $part = New-Object System.Collections.Generic.List[string]
  foreach ($line in @(Ui-LogLines)) {
    if ($line -cmatch '^TestDriver: line ([0-9]+): ') {
      if ([int]$Matches[1] -gt $last) { break }
      $ran = $true
    }
    $part.Add($line)
  }
  if (-not $ran) { Ui-Fail "${Code}: the start's steps did not run" }
  Check-Start $Code $part.ToArray()
}

# Layouts code: what the "# Layouts:" line of the language's script names:
# 'Floating', 'Docked and Floating' or '' (Docked).
function Layouts([string]$Code) {
  $lines = @(Get-Content -LiteralPath (Script-File "language-$Code"))
  if ($lines -cmatch '^# Layouts: Docked and Floating') { return 'Docked and Floating' }
  if ($lines -cmatch '^# Layouts: Floating$') { return 'Floating' }
  if ($lines -cmatch '^# Layouts:') { Ui-Fail "language-$Code.mitcad-ui: a '# Layouts:' line this test does not know" }
  return ''
}

# The toolbar's labels under the icons (Floating's default, mitcad#1990) for
# the next starts: the Docked ones have icons only (Ui-StartApp).
function Labels-UnderIcons {
  Set-Content -Encoding ascii $ini ($baseIni + @('[appearance]', 'ribbonLabels=labels'))
}

# Run-LanguageFloating code: the language's own steps once more in the
# Floating layout, where its script asks for both (mitcad#2779).
function Run-LanguageFloating([string]$Code) {
  if ((Layouts $Code) -ne 'Docked and Floating') { return }
  Labels-UnderIcons
  Run-Language "$Code-floating" (Script-File "language-$Code") @("--language=$Code", '--chrome=floating')
  Write-Host "ok   $Code floating: the same checks in the Floating layout, labels under the icons"
}

if ($Language) {
  # The scripts expect the language as --language chose it.
  $env:MITCAD_TEST_LANGUAGE_REASON = '--language'
  if ((Layouts $Language) -eq 'Floating') {
    Labels-UnderIcons
    Run-LanguageStart $Language @('--chrome=floating')
    Write-Host "ok   ${Language}: translated tabs, command search and model message, in the Floating layout with labels under the icons"
  } else {
    Run-LanguageStart $Language
    Write-Host "ok   ${Language}: translated tabs, command search and model message"
    Run-LanguageFloating $Language
  }
  Write-Host "PASS: $Language interface language"
  exit 0
}

$env:MITCAD_TEST_LANGUAGE_REASON = 'MITCAD_LANGUAGE'
Run-Language 'default' (Script-File 'language-en') @()
# Ui-StartApp sets it (unlike the Linux library, which exports it when it is
# sourced), so it is checked after the first start.
if ($env:MITCAD_LANGUAGE -ne 'en') { Ui-Fail 'ui-windows-lib.ps1 does not set MITCAD_LANGUAGE=en' }
Write-Host 'ok   default: English, as every UI test starts'

Set-Content -Encoding ascii $ini ($baseIni + @('[interface]', 'language=fi'))
$env:MITCAD_TEST_LANGUAGE_REASON = '--language'
Run-Language 'en' (Script-File 'language-en') @('--language=en')
Write-Host 'ok   en: --language en over a stored Finnish preference'

Run-LanguageStart 'fi'
if (-not ((Get-Content $ini) -contains 'language=en')) { Ui-Fail 'fi: English is not saved as interface/language' }
Write-Host 'ok   fi: Finnish tabs, the command search by the English name, the preference saved'

# English and Finnish in the Floating layout too, when their scripts ask for
# it (the other languages' tests do so for theirs).
Run-LanguageFloating 'en'
Run-LanguageFloating 'fi'

if (Test-Path (Join-Path (Split-Path $App) 'translations\mitcad_xx.qm')) {
  Run-Language 'pseudo' (Script-File 'language-pseudo') @('--language=xx')
  Write-Host 'ok   pseudo: every text marked and longer, no group caption cut'
} else {
  Write-Host 'skip pseudo: no translations\mitcad_xx.qm beside mitcad.exe (not a test build)'
}
Write-Host 'PASS: interface language startup and ribbon, search and model-message checks'
