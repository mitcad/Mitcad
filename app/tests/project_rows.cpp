// SPDX-License-Identifier: MIT
// The Projects panel's rows (mitcad#529): a project's state as compact marks
// with the full words for the tooltip and the log's words as before, and a
// long name elided in the middle, its start and end kept.
#include "UnitTests.hpp"
#include "projects/ProjectRowText.hpp"

#include <cstdio>

#include <QChar>
#include <QFont>
#include <QFontMetrics>
#include <QString>

#include "projects/ProjectsTree.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kDot = QStringLiteral(" ") + QChar(0x00B7) + QStringLiteral(" ");

void projectMarkTests() {
  ProjectRow local;
  local.kind = ProjectRow::Kind::Local;
  RowMarks marks = projectMarks(local, -1, -1, QString(), false);
  // The row's own icon tells Local: no marks.
  CHECK(marks.text.isEmpty() && marks.icon.isEmpty());
  CHECK(marks.full == QStringLiteral("Local"));
  CHECK(marks.logged() == QStringLiteral("none"));
  ProjectRow cloud;
  cloud.kind = ProjectRow::Kind::Cloud;
  marks = projectMarks(cloud, 0, 0, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud-synced"));
  CHECK(marks.text.isEmpty());
  // "Git" for people (mitcad#2336, the storage's name since mitcad#2628);
  // the logs' words stay "cloud".
  CHECK(marks.full == QStringLiteral("Git") + kDot + QString(QChar(0x2713)));
  CHECK(marks.words == QStringLiteral("cloud, synced"));
  marks = projectMarks(cloud, 2, 1, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud"));
  CHECK(marks.text == QString(QChar(0x2191)) + QStringLiteral("2 ") + QString(QChar(0x2193)) + QStringLiteral("1"));
  CHECK(marks.words == QStringLiteral("cloud, ahead 2, behind 1"));
  marks = projectMarks(cloud, -1, -1, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud"));
  CHECK(marks.words == QStringLiteral("cloud, not synced"));
  marks = projectMarks(cloud, 3, 0, QStringLiteral("network"), false);
  CHECK(marks.icon == QStringLiteral("cloud-offline"));
  CHECK(marks.text == QString(QChar(0x2191)) + QStringLiteral("3"));
  CHECK(marks.words == QStringLiteral("cloud, offline"));
  marks = projectMarks(cloud, 0, 0, QStringLiteral("auth_failed"), false);
  CHECK(marks.icon == QStringLiteral("warning"));
  CHECK(marks.words == QStringLiteral("cloud, sign-in needed"));
  marks = projectMarks(cloud, 0, 0, QString(), true);
  CHECK(marks.icon == QStringLiteral("warning"));
  CHECK(marks.words == QStringLiteral("cloud, conflict"));
  // A MitCad Cloud project (mitcad#1957): its space, saves that wait, a
  // save that needs a choice.
  ProjectRow mitcadCloud;
  mitcadCloud.kind = ProjectRow::Kind::MitCadCloud;
  mitcadCloud.cloudSpace = QStringLiteral("Example Machines");
  marks = projectMarks(mitcadCloud, -1, -1, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud-synced"));
  CHECK(marks.full == QStringLiteral("MitCad Cloud") + kDot + QStringLiteral("Example Machines"));
  CHECK(marks.words == QStringLiteral("mitcad cloud, Example Machines"));
  mitcadCloud.cloudWaiting = 2;
  marks = projectMarks(mitcadCloud, -1, -1, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud-offline"));
  CHECK(marks.text == QString(QChar(0x2191)) + QStringLiteral("2"));
  CHECK(marks.words == QStringLiteral("mitcad cloud, Example Machines, 2 waiting"));
  mitcadCloud.cloudNeedsChoice = 1;
  marks = projectMarks(mitcadCloud, -1, -1, QString(), false);
  CHECK(marks.icon == QStringLiteral("warning"));
  CHECK(marks.words == QStringLiteral("mitcad cloud, Example Machines, needs a choice"));
  ProjectRow unchosen;
  unchosen.kind = ProjectRow::Kind::Local;
  unchosen.noRemoteChosen = true;
  marks = projectMarks(unchosen, -1, -1, QString(), false);
  CHECK(marks.icon == QStringLiteral("cloud") && marks.text == QStringLiteral("?"));
  CHECK(marks.words == QStringLiteral("cloud, no remote chosen"));
  ProjectRow missing;
  missing.kind = ProjectRow::Kind::Missing;
  CHECK(projectMarks(missing, -1, -1, QString(), false).icon == QStringLiteral("warning"));
  CHECK(projectMarks(missing, -1, -1, QString(), false).words == QStringLiteral("missing"));
  ProjectRow none;
  none.kind = ProjectRow::Kind::NoHistory;
  CHECK(projectMarks(none, -1, -1, QString(), false).words == QStringLiteral("no versions"));
  CHECK(projectMarks(none, -1, -1, QString(), false).full == QStringLiteral("No versions"));
}

void elisionTests() {
  const QFontMetrics metrics{QFont()};
  // A design's name of 55 characters.
  const QString name = QStringLiteral("mounting-bracket-for-the-left-side-motor-assembly-rev-b");
  const int whole = metrics.horizontalAdvance(name);
  // Wide enough: the whole name.
  CHECK(elideMiddle(name, metrics, whole) == name);
  CHECK(elideMiddle(name, metrics, whole + 50) == name);
  // A third of it: elided in the middle, its start and end kept, within the
  // width.
  const QString elided = elideMiddle(name, metrics, whole / 3);
  CHECK(elided != name);
  // Qt writes the ellipsis character, or three dots where the font lacks
  // its glyph (the default font of the Windows test run).
  const QString mark = elided.contains(QChar(0x2026)) ? QString(QChar(0x2026)) : QStringLiteral("...");
  CHECK(elided.contains(mark));
  CHECK(!elided.startsWith(mark) && !elided.endsWith(mark));
  const qsizetype cut = elided.indexOf(mark);
  CHECK(cut > 0 && name.startsWith(elided.left(cut)));
  CHECK(name.endsWith(elided.mid(cut + mark.size())));
  CHECK(metrics.horizontalAdvance(elided) <= whole / 3);
  // A short name fits as it is.
  CHECK(elideMiddle(QStringLiteral("plate"), metrics, whole / 3) == QStringLiteral("plate"));
  // No room: nothing, never more than the width.
  CHECK(metrics.horizontalAdvance(elideMiddle(name, metrics, 0)) <= metrics.horizontalAdvance(QChar(0x2026)));
}

} // namespace

int projectRowTests() {
  failures = 0;
  projectMarkTests();
  elisionTests();
  return failures;
}
MITCAD_UNIT_TEST(projectRowTests);
