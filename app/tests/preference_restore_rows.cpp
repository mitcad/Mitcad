// SPDX-License-Identifier: MIT
// Restore Defaults and the rows of Preferences (mitcad#6407): every row of
// the placement table (view/PreferencePages) is named by a reset of
// ViewController::restorePreferenceDefaults, resetsRow("<row>", ...) or
// reset("<row>", ...), or is one of the few rows kept on purpose listed
// here, never both, so that a later row cannot be forgotten; the rows that
// one reset puts back are on one page, as only its first name is asked
// about. Read from the source (view/PreferencesRestore.cpp): the function
// needs the whole application. What the named resets save is checked by the
// UI test preferences-restore.
#include "UnitTests.hpp"
#include "view/PreferencePages.hpp"

#include <cstdio>

#include <QFile>
#include <QIODevice>
#include <QList>
#include <QRegularExpression>
#include <QString>
#include <QStringList>

// Set by tests/unit/preference_restore_rows.cmake.
#ifndef MITCAD_TEST_PREFERENCES_RESTORE
#define MITCAD_TEST_PREFERENCES_RESTORE ""
#endif

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "preference_restore_rows.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

// The rows without a reset, and why.
QStringList keptRows() {
  return {
      // Kept on purpose, as the question before the reset says.
      QStringLiteral("missingFileFolders"),
      QStringLiteral("boardModelFolders"),
      QStringLiteral("panelLayoutList"),
      // A button that acts at once, not a setting.
      QStringLiteral("restoreDefaultLayout"),
      // Texts beside a setting: nothing to reset.
      QStringLiteral("text:Recovery folder:"),
      QStringLiteral("preferencesLanguageNote"),
      QStringLiteral("preferencesDefaultDistanceNote"),
      QStringLiteral("nativeMacInterfaceNote"),
      QStringLiteral("renderDeviceNote"),
      QStringLiteral("interfaceSizeNote"),
      QStringLiteral("browserBackgroundNote"),
  };
}

// The rows each reset of `source` names, a list for each.
QList<QStringList> namedRows(QString source) {
  static const QRegularExpression comment(QStringLiteral("//[^\\n]*"));
  static const QRegularExpression call(
      QStringLiteral("\\breset(?:sRow)?\\(\\s*(\"[^\"]*\"(?:\\s*,\\s*\"[^\"]*\")*)"));
  static const QRegularExpression literal(QStringLiteral("\"([^\"]*)\""));
  source.remove(comment);
  QList<QStringList> resets;
  QRegularExpressionMatchIterator calls = call.globalMatch(source);
  while (calls.hasNext()) {
    QStringList rows;
    QRegularExpressionMatchIterator names = literal.globalMatch(calls.next().captured(1));
    while (names.hasNext()) {
      rows << names.next().captured(1);
    }
    resets << rows;
  }
  return resets;
}

void readerTests() {
  // What the check below relies on: a comment does not count, a reset over
  // two lines does, with every row it names.
  const QList<QStringList> resets =
      namedRows(QStringLiteral("if (resetsRow(\"a\")) {\n// resetsRow(\"b\")\nreset(\"c\", general.c, defaults.c);\n"
                               "if (resetsRow(\"d\",\n              \"e\")) {\nresets(\"f\")"));
  QStringList read;
  for (const QStringList& rows : resets) {
    read << rows.join(QLatin1Char('+'));
  }
  check(read.join(QLatin1Char(' ')) == QLatin1String("a c d+e"),
        QStringLiteral("the resets are read from the source, not %1").arg(read.join(QLatin1Char(' '))), __LINE__);
}

void coverageTests() {
  QFile file(QStringLiteral(MITCAD_TEST_PREFERENCES_RESTORE));
  const bool opened = file.open(QIODevice::ReadOnly);
  check(opened, QStringLiteral("Restore Defaults' source is read from ") + file.fileName(), __LINE__);
  if (!opened) {
    return;
  }
  QStringList named;
  for (const QStringList& rows : namedRows(QString::fromUtf8(file.readAll()))) {
    const QString page = preferencePageOfRow(rows.constFirst());
    for (const QString& row : rows) {
      const QString own = preferencePageOfRow(row);
      check(!own.isEmpty(), QStringLiteral("the reset row %1 is in the placement table").arg(row), __LINE__);
      check(own == page,
            QStringLiteral("%1 is on the page of %2, whose reset puts it back").arg(row, rows.constFirst()), __LINE__);
      named << row;
    }
  }
  const QStringList kept = keptRows();
  for (const PreferenceRowPlace& place : preferenceRowPlaces()) {
    const QString row = QLatin1String(place.key);
    const bool isReset = named.contains(row);
    const bool isKept = kept.contains(row);
    check(isReset || isKept,
          QStringLiteral("Restore Defaults of the page %1 resets %2 (or it is listed as kept)")
              .arg(QLatin1String(place.page), row),
          __LINE__);
    check(!(isReset && isKept), QStringLiteral("%1 is listed as kept, and reset").arg(row), __LINE__);
  }
  for (const QString& row : kept) {
    check(!preferencePageOfRow(row).isEmpty(),
          QStringLiteral("the kept row %1 is in the placement table").arg(row), __LINE__);
  }
}

} // namespace

int preferenceRestoreRowsTests() {
  failures = 0;
  readerTests();
  coverageTests();
  return failures;
}
MITCAD_UNIT_TEST(preferenceRestoreRowsTests);
