# SPDX-License-Identifier: MIT
# check-all sources: app/translations app/framework/Language.cpp cmake/Translations.cmake
# check-all sources: app/framework/TestDriverWalk.cpp app/files/MainWindowFiles.cpp
# check-all sources: tools/ui-scripts/language-start.mitcad-ui
# An interface language's start test (mitcad#2793, in place of the language
# walk): MitCad starts in the language, every menu is filled in it and Qt's
# own file dialog opens with its labels from Qt's catalogue of the language.
# The shared script is also run on Linux before each language's own steps
# in its language test (ui_language_start_run, tools/ui-language-lib.sh,
# mitcad#6038). The commands are walked once, in English
# (tools/ui-windows-command-walk-test.ps1).
param(
  [string]$App,
  [string]$Language,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-language-start'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

if ($Language -cnotmatch '^[a-z]{2,3}(?:_[A-Z]{2})?$' -or $Language -eq 'en') {
  Ui-Fail 'pass a translated interface language as -Language'
}

Ui-Init $App $Out $QtBin @{}
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_LOG_UNTRANSLATED = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/language-start.mitcad-ui'
Ui-StartApp $Language @('--ui=qt', '--no-mcp', "--language=$Language")
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(180000)) { Ui-Fail "${Language}: the start test timed out" }
if ($script:UiProcess.ExitCode -ne 0) {
  Ui-Fail "${Language}: the start test failed (exit code $($script:UiProcess.ExitCode))"
}
Ui-ExpectLog 'TestDriver: done' "${Language}: the steps of language-start"

$lines = @(Ui-LogLines)
if ($lines -cnotcontains "Language: $Language (--language)") {
  Ui-Fail "${Language}: MitCad did not start in the requested language"
}
$menus = @($lines | Where-Object { $_ -cmatch '^Walk: [1-9][0-9]* menus$' })
if ($menus.Count -eq 0) { Ui-Fail "${Language}: no menu was filled" }
$menus | ForEach-Object { Write-Host "     $_" }

# Qt owns the strings in these contexts (the same list as the Linux start
# test's, tools/ui-language-start-log.sh). Its file-dialog labels below are
# expected to be translated by Qt itself, as in the Linux start test. The
# keychain library's own messages (QtKeychain, contexts QKeychain::...) are
# not MitCad's texts either (mitcad#3145). The model's messages are logged
# as "Untranslated model message:", which this check does not count.
$qtOwn = '^(Untranslated|Fallback): (QShortcut|QKeySequence|QFileDialog|QFileSystemModel|QAbstractFileIconProvider|QProgressBar|QGuiApplication|QPlatformTheme|QDialogButtonBox|QMessageBox|QLineEdit|QWidgetTextControl|QUnicodeControlCharacterMenu|QScrollBar|QColorDialog|QInputDialog|QSpinBox|QAbstractSpinBox|QCalendarWidget|QToolButton|QDockWidget|QMdiSubWindow|QTabBar|QComboBox|QErrorMessage|QSystemTrayIcon|QAccessibleButton|QAccessibleActionInterface|QPlainTextEdit|QTextControl|QMenuBar|QCocoaMenuBar|QKeychain::[A-Za-z]+): '
$qtFileDialog = '^(Untranslated|Fallback): QFileDialog: (&?Look in:|Files of &?type:|File &?name:)'
# A bundle of an integration branch (one other than dev and main) carries
# MitCad's untranslated texts until its merge into dev (mitcad#1335): with
# MITCAD_UNTRANSLATED_ALLOWED=1 its "Untranslated:" and "Fallback:" lines are
# notes, as in the Linux start test; Qt's contexts count as before.
$allowed = $env:MITCAD_UNTRANSLATED_ALLOWED -eq '1'
$where = ''
$notes = New-Object System.Collections.Generic.List[string]
$missing = @(foreach ($line in $lines) {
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
$qtCatalogue = @($lines | Where-Object { $_ -clike "Language: Qt's catalogue qtbase_$Language.qm *" })
$qtCatalogue | ForEach-Object { Write-Host "     $_" }
if ($qtCatalogue.Count -gt 0 -and $qtCatalogue[0] -cnotlike '* loaded') {
  Ui-Fail "${Language}: Qt's own catalogue was not loaded: $($qtCatalogue[0])"
}
if ($missing.Count -gt 0) {
  Ui-Fail "${Language}: $($missing.Count) texts untranslated or found without context"
}

Ui-StopApp
Write-Host "PASS: $Language interface start"
