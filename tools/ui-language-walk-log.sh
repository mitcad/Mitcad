# SPDX-License-Identifier: MIT
# Shared Linux and macOS assertions for tools/ui-scripts/language-walk.mitcad-ui.
ui_check_language_walk() {
  local locale=$1 log=$2 own found qt_dialog
  if ! grep -qxF "Language: $locale (--language)" "$log"; then
    echo "FAIL: $locale: MitCad did not start in the requested language" >&2
    return 1
  fi
  if ! grep -qE '^Walk: [1-9][0-9]* commands$' "$log"; then
    echo "FAIL: $locale: no command was walked" >&2
    return 1
  fi
  grep -E '^Walk: [0-9]+ (menus|rows|commands)$' "$log" | sed 's/^/     /'
  # Qt's own catalogue of the language translates Qt's texts, its file
  # dialog's labels among them (mitcad#2753): said by its cause.
  if grep -qF "Language: Qt's catalogue qtbase_$locale.qm not loaded" "$log"; then
    grep -F "Language: Qt's catalogue qtbase_$locale.qm" "$log" | sed 's/^/     /'
    echo "FAIL: $locale: Qt's own catalogue was not loaded" >&2
    return 1
  fi

  # Qt supplies the messages of these contexts through its own catalogue.
  own='^(Untranslated|Fallback): (QShortcut|QKeySequence|QFileDialog|QFileSystemModel|QAbstractFileIconProvider|QProgressBar|QGuiApplication|QPlatformTheme|QDialogButtonBox|QMessageBox|QLineEdit|QWidgetTextControl|QUnicodeControlCharacterMenu|QScrollBar|QColorDialog|QInputDialog|QSpinBox|QAbstractSpinBox|QCalendarWidget|QToolButton|QDockWidget|QMdiSubWindow|QTabBar|QComboBox|QErrorMessage|QSystemTrayIcon|QAccessibleButton|QAccessibleActionInterface|QPlainTextEdit|QTextControl|QMenuBar|QCocoaMenuBar): '
  found=$(awk -v own="$own" '
    /^Walk: (command|context menu|menu )/ { where = $0; next }
    /^TestDriver: line / { where = $0; next }
    /^(Untranslated|Fallback): / && $0 !~ own { print "     " $0 "  (" where ")" }
  ' "$log")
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
  echo "ok   $locale: the walk found no untranslated text or context fallback"
}
