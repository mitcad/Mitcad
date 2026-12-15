# SPDX-License-Identifier: MIT
# Shared Linux and macOS assertions of an interface language's start test
# (tools/ui-scripts/language-start.mitcad-ui, mitcad#2793).
ui_check_language_start() {
  local locale=$1 log=$2 own found qt_dialog allowed notes noted
  if ! grep -qxF "Language: $locale (--language)" "$log"; then
    echo "FAIL: $locale: MitCad did not start in the requested language" >&2
    return 1
  fi
  if ! grep -qE '^Walk: [1-9][0-9]* menus$' "$log"; then
    echo "FAIL: $locale: no menu was filled" >&2
    return 1
  fi
  grep -E '^Walk: [0-9]+ menus$' "$log" | sed 's/^/     /'
  # Qt's own catalogue of the language translates Qt's texts, its file
  # dialog's labels among them (mitcad#2753): said by its cause.
  if grep -qF "Language: Qt's catalogue qtbase_$locale.qm not loaded" "$log"; then
    grep -F "Language: Qt's catalogue qtbase_$locale.qm" "$log" | sed 's/^/     /'
    echo "FAIL: $locale: Qt's own catalogue was not loaded" >&2
    return 1
  fi

  # Qt supplies the messages of these contexts through its own catalogue;
  # the keychain library's own messages (QtKeychain, contexts QKeychain::...)
  # are not MitCad's texts either (mitcad#3145). Qt also owns the
  # Cocoa menu texts and the local-server diagnostics.
  own='^(Untranslated|Fallback): (QShortcut|QKeySequence|QFileDialog|QFileSystemModel|QAbstractFileIconProvider|QProgressBar|QGuiApplication|QPlatformTheme|QDialogButtonBox|QMessageBox|QLineEdit|QWidgetTextControl|QUnicodeControlCharacterMenu|QScrollBar|QColorDialog|QInputDialog|QSpinBox|QAbstractSpinBox|QCalendarWidget|QToolButton|QDockWidget|QMdiSubWindow|QTabBar|QComboBox|QErrorMessage|QSystemTrayIcon|QAccessibleButton|QAccessibleActionInterface|QPlainTextEdit|QTextControl|QMenuBar|QCocoaMenuBar|QCocoaMenuItem|MAC_APPLICATION_MENU|QLocalServer|QKeychain::[A-Za-z]+): '
  # A bundle of an integration branch (one other than dev and main) carries
  # MitCad's untranslated texts until its merge into dev, where they are
  # translated once (mitcad#1335): with MITCAD_UNTRANSLATED_ALLOWED=1 its
  # "Untranslated:" and "Fallback:" lines (a text found only without its
  # context, the same missing translation) are notes, not failures. Qt's
  # contexts and Qt's file dialog's labels fail as before.
  allowed=0
  [ "${MITCAD_UNTRANSLATED_ALLOWED:-}" = 1 ] && allowed=1
  notes=$(awk -v own="$own" -v allowed="$allowed" '
    /^Walk: menu / { where = $0; next }
    /^TestDriver: line / { where = $0; next }
    allowed && /^(Untranslated|Fallback): / && $0 !~ own { print "     note: " $0 "  (" where ")" }
  ' "$log")
  found=$(awk -v own="$own" -v allowed="$allowed" '
    /^Walk: menu / { where = $0; next }
    /^TestDriver: line / { where = $0; next }
    allowed && /^(Untranslated|Fallback): / && $0 !~ own { next }
    /^(Untranslated|Fallback): / && $0 !~ own { print "     " $0 "  (" where ")" }
  ' "$log")
  if [ -n "$notes" ]; then
    printf '%s\n' "$notes" | head -n 20
    noted=$(printf '%s\n' "$notes" | wc -l)
    [ "$noted" -le 20 ] || echo "     note: $((noted - 20)) more such lines in the application's log"
    echo "note $locale: $noted text(s) of MitCad untranslated, allowed on an integration line (MITCAD_UNTRANSLATED_ALLOWED=1)"
  fi
  if [ -n "$found" ]; then
    printf '%s\n' "$found"
    echo "FAIL: $locale: text of MitCad is untranslated or missing its context" >&2
    return 1
  fi
  qt_dialog=$(awk '/^(Untranslated|Fallback): QFileDialog: (&?Look in:|Files of &?type:|File &?name:)/ && !seen[$0]++' "$log")
  if [ -n "$qt_dialog" ]; then
    printf '%s\n' "$qt_dialog"
    echo "FAIL: $locale: Qt's file dialog has English labels (qtbase_$locale.qm)" >&2
    return 1
  fi
  if [ -n "$notes" ]; then
    echo "ok   $locale: started in the language, Qt's file dialog translated, its menus' untranslated texts allowed (integration line)"
    return 0
  fi
  echo "ok   $locale: started in the language, its menus and Qt's file dialog translated"
}
