// SPDX-License-Identifier: MIT
// Numbered image files (mitcad#5432, framework/NumberedFileName and
// view/QuickSnapshot): Quick Snapshot's `<design>_001.png`, `_002`, … and
// the Render workspace's Save… of a render of the view, `<design>-001`, …:
// one more than the highest number of the series in the folder, never a
// file that is there; other bases, separators and extensions are no part of
// the series; Quick Snapshot's format is PNG unless JPEG is chosen.
#include "UnitTests.hpp"
#include "framework/NumberedFileName.hpp"
#include "view/QuickSnapshot.hpp"

#include <cstdio>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "numbered_file_name.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void touch(const QTemporaryDir& folder, const QString& name) {
  QFile file(folder.filePath(name));
  if (file.open(QIODevice::WriteOnly)) {
    file.write("x");
  }
}

QString nameOf(const QString& path) { return QFileInfo(path).fileName(); }

} // namespace

int numberedFileNameTests() {
  failures = 0;
  using mitcad::nextNumberedFile;
  QTemporaryDir folder;
  CHECK(folder.isValid());

  // An empty folder: the first of the series, three digits.
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket_001.png"));
  CHECK(QFileInfo(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                   QStringLiteral("png")))
            .absolutePath() == QFileInfo(folder.path()).absoluteFilePath());
  // Without a folder: the file name alone.
  CHECK(nextNumberedFile(QString(), QStringLiteral("Bracket"), QStringLiteral("-"), QStringLiteral("png")) ==
        QStringLiteral("Bracket-001.png"));

  // One more than the highest number there: twice in a row 001, then 002.
  touch(folder, QStringLiteral("Bracket_001.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket_002.png"));
  touch(folder, QStringLiteral("Bracket_007.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket_008.png"));
  // The extension regardless of case.
  touch(folder, QStringLiteral("Bracket_009.PNG"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket_010.png"));
  // Not of the series: another extension, separator, base or a name with
  // more after the number.
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("jpg"))) == QStringLiteral("Bracket_001.jpg"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("-"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket-001.png"));
  touch(folder, QStringLiteral("Bracket 2_050.png"));
  touch(folder, QStringLiteral("Bracket_060 copy.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Bracket"), QStringLiteral("_"),
                                QStringLiteral("png"))) == QStringLiteral("Bracket_010.png"));
  // A base with characters a pattern would read: taken as they are.
  touch(folder, QStringLiteral("a+b (1)-004.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("a+b (1)"), QStringLiteral("-"),
                                QStringLiteral("png"))) == QStringLiteral("a+b (1)-005.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("a+b"), QStringLiteral("-"), QStringLiteral("png"))) ==
        QStringLiteral("a+b-001.png"));
  // Past 999: four digits.
  touch(folder, QStringLiteral("Big_999.png"));
  CHECK(nameOf(nextNumberedFile(folder.path(), QStringLiteral("Big"), QStringLiteral("_"), QStringLiteral("png"))) ==
        QStringLiteral("Big_1000.png"));

  // Quick Snapshot: the design's name, "Snapshot" for an unnamed design,
  // .png or .jpg by the format; never a file that is there.
  CHECK(nameOf(mitcad::quickSnapshotPath(folder.path(), QStringLiteral("Bracket"), QStringLiteral("png"))) ==
        QStringLiteral("Bracket_010.png"));
  CHECK(nameOf(mitcad::quickSnapshotPath(folder.path(), QString(), QStringLiteral("png"))) ==
        QStringLiteral("Snapshot_001.png"));
  CHECK(nameOf(mitcad::quickSnapshotPath(folder.path(), QStringLiteral("Bracket"), QStringLiteral("jpeg"))) ==
        QStringLiteral("Bracket_001.jpg"));
  CHECK(!QFileInfo::exists(mitcad::quickSnapshotPath(folder.path(), QStringLiteral("Bracket"), QStringLiteral("png"))));
  CHECK(mitcad::quickSnapshotExtension(QStringLiteral("jpeg")) == QStringLiteral("jpg"));
  CHECK(mitcad::quickSnapshotExtension(QStringLiteral("png")) == QStringLiteral("png"));

  // Its format setting: PNG by default and for anything unknown, JPEG when
  // chosen.
  QSettings settings(folder.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  CHECK(mitcad::quickSnapshotFormat(settings) == QStringLiteral("png"));
  mitcad::setQuickSnapshotFormat(settings, QStringLiteral("jpeg"));
  CHECK(mitcad::quickSnapshotFormat(settings) == QStringLiteral("jpeg"));
  mitcad::setQuickSnapshotFormat(settings, QStringLiteral("tiff"));
  CHECK(mitcad::quickSnapshotFormat(settings) == QStringLiteral("png"));
  return failures;
}
MITCAD_UNIT_TEST(numberedFileNameTests);
