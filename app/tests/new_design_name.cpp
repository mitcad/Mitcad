// SPDX-License-Identifier: MIT
// The names of new designs (mitcad#8218, framework/NewDesignName): the
// pattern's tokens at a fixed time, what is no file's name on some system,
// the next free name in a folder, and a folder that cannot be used.
#include "UnitTests.hpp"
#include "framework/NewDesignName.hpp"

#include <cstdio>

#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QIODevice>
#include <QTemporaryDir>
#include <QTime>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "new_design_name.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void patternTests() {
  const QDateTime when(QDate(2026, 12, 7), QTime(5, 3, 9));
  const auto name = [&when](const char* pattern) { return newDesignNameFrom(QString::fromUtf8(pattern), when); };
  CHECK(name("{YY}{MM}{DD}_{HH}{mm}") == QStringLiteral("261207_0503"));
  // Months and minutes differ by case only; other text stays, an unknown
  // token too; a typed .mitcad is not doubled.
  CHECK(name(" Part {YYYY}-{MM} {mm}{ss} {week}.mitcad ") == QStringLiteral("Part 2026-12 0309 {week}"));
  CHECK(name("  ").isEmpty() && newDesignPatternProblem(QStringLiteral("  ")).isEmpty());
  for (const char* refused : {"{HH}:{mm}", "a/b", "a\\b", "what?", "a\tb", ".{YY}", ".mitcad", "con", "LPT1.{YY}"}) {
    const QString pattern = QString::fromUtf8(refused);
    if (!name(refused).isEmpty() || newDesignPatternProblem(pattern).isEmpty()) {
      std::fprintf(stderr, "new_design_name.cpp:%d: check failed: '%s' is refused\n", __LINE__, refused);
      ++failures;
    }
  }
  CHECK(name("COM10") == QStringLiteral("COM10"));
  CHECK(name(QByteArray(300, 'x').constData()).isEmpty());
}

void folderTests() {
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString base = QStringLiteral("Part");
  const auto touch = [&folder](const QString& name) {
    QFile file(folder.filePath(name));
    return file.open(QIODevice::WriteOnly);
  };
  CHECK(freeDesignName(base, namesTakenIn(folder.path())) == base);
  CHECK(touch(QStringLiteral("part.MITCAD"))); // the same file on some systems
  CHECK(freeDesignName(base, namesTakenIn(folder.path())) == QStringLiteral("Part_2"));
  CHECK(touch(QStringLiteral("Part_2.mitcad")));
  CHECK(freeDesignName(base, namesTakenIn(folder.path())) == QStringLiteral("Part_3"));

  CHECK(newDesignFolderProblem(folder.path()).isEmpty());
  CHECK(namesTakenIn(folder.path()).size() == 2); // the look leaves nothing there
  CHECK(!newDesignFolderProblem(folder.filePath(QStringLiteral("gone"))).isEmpty());
  CHECK(!newDesignFolderProblem(QString()).isEmpty());
  CHECK(!newDesignFolderProblem(QStringLiteral(".")).isEmpty()); // where MitCad was started is no choice
}

} // namespace

int newDesignNameTests() {
  failures = 0;
  patternTests();
  folderTests();
  return failures;
}
MITCAD_UNIT_TEST(newDesignNameTests);
