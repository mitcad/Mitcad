// SPDX-License-Identifier: MIT
// A mill setup's toolpath patterns in the app (PT2, cam/CamPatterns.hpp):
// the Browser's words for a pattern, the panel's directions and Skipped
// Copies, and the setup's patterns as cam_setup_edit takes them (worked-out
// values left out; a pattern added, changed, suppressed, taken away; an
// operation out of its pattern, the first or last only).
#include "UnitTests.hpp"
#include "cam/CamPatterns.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_patterns.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace cam = mitcad::cam;

QJsonObject op(int id, const char* name) {
  return {{QStringLiteral("id"), id}, {QStringLiteral("name"), QString::fromLatin1(name)}};
}

// A setup as cam_setups gives it: Facing 1 (7), Contour 1 (8), Drill 1 (9),
// Chamfer 1 (10); Plates holds 8, 9, 10 with its worked-out values.
QJsonObject setup() {
  const QJsonObject plates{
      {QStringLiteral("name"), QStringLiteral("Plates")},
      {QStringLiteral("operations"), QJsonArray{9, 8, 10}},
      {QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QStringLiteral("linear")},
                                           {QStringLiteral("count"), 3}}},
      {QStringLiteral("count"), 3},
      {QStringLiteral("spacings"), QJsonArray{50.0}},
      {QStringLiteral("copies"), QJsonArray{}},
      {QStringLiteral("warning"), QStringLiteral("overlaps")}};
  return {{QStringLiteral("operations"),
           QJsonArray{op(7, "Facing 1"), op(8, "Contour 1"), op(9, "Drill 1"), op(10, "Chamfer 1")}},
          {QStringLiteral("patterns"), QJsonArray{plates}}};
}

} // namespace

int camPatternsTests() {
  // Directions as the panel's choices and in words.
  CHECK(cam::patternDirectionChoice(QJsonArray{2.0, 0.0}) == QStringLiteral("x"));
  CHECK(cam::patternDirectionChoice(QJsonArray{0.0, -1.0}) == QStringLiteral("-y"));
  CHECK(cam::patternDirectionChoice(QJsonArray{1.0, 1.0}) == QStringLiteral("other"));
  CHECK(cam::patternDirection(QStringLiteral("-x")) == (QJsonArray{-1.0, 0.0}));
  CHECK(cam::patternDirectionWords(QJsonArray{0.0, 1.0}) == QStringLiteral("Y"));

  // The Browser's words.
  const QJsonObject s = setup();
  const QJsonObject plates = s.value(QStringLiteral("patterns")).toArray().at(0).toObject();
  CHECK(cam::patternWords(plates) == QStringLiteral("3 copies, 50 mm apart along X, order by operation"));
  QJsonObject grid = plates;
  grid.insert(QStringLiteral("kind"), QJsonObject{{QStringLiteral("type"), QStringLiteral("grid")},
                                                  {QStringLiteral("count"), 2},
                                                  {QStringLiteral("count2"), 3}});
  grid.insert(QStringLiteral("spacings"), QJsonArray{50.0, 40.5});
  grid.insert(QStringLiteral("order"), QStringLiteral("preserve_order"));
  grid.insert(QStringLiteral("skipped"), QJsonArray{3, 5});
  grid.insert(QStringLiteral("work_offsets"), true);
  CHECK(cam::patternWords(grid) == QStringLiteral("2 × 3 copies, 50 mm along X and 40.5 mm along Y, preserve order, "
                                                  "copies 3, 5 skipped, a work offset each"));
  QJsonObject byTool = plates;
  byTool.insert(QStringLiteral("order"), QStringLiteral("by_tool"));
  CHECK(cam::patternWords(byTool) == QStringLiteral("3 copies, 50 mm apart along X, order by tool"));
  // In the design's length unit (mitcad#6478).
  CHECK(cam::patternWords(plates, QStringLiteral("mm")) ==
        QStringLiteral("3 copies, 50 mm apart along X, order by operation"));
  CHECK(cam::patternWords(plates, QStringLiteral("in")) ==
        QStringLiteral("3 copies, 1.9685 in apart along X, order by operation"));
  CHECK(cam::patternWords(grid, QStringLiteral("in")) ==
        QStringLiteral("2 × 3 copies, 1.9685 in along X and 1.5945 in along Y, preserve order, copies 3, 5 skipped, a "
                       "work offset each"));

  // Which pattern an operation is in; its operations in the setup's order.
  CHECK(cam::patternOfOperation(s, 9) == 0);
  CHECK(cam::patternOfOperation(s, 7) == -1);
  CHECK((cam::patternOperations(s, 0) == QList<int>{8, 9, 10}));

  // As cam_setup_edit takes them: the worked-out values left out.
  const QJsonArray kept = cam::patternsWith(s, 0, plates);
  CHECK(kept.size() == 1);
  CHECK(!kept.at(0).toObject().contains(QStringLiteral("spacings")));
  CHECK(!kept.at(0).toObject().contains(QStringLiteral("warning")));
  CHECK(kept.at(0).toObject().value(QStringLiteral("name")).toString() == QStringLiteral("Plates"));
  const QJsonArray added =
      cam::patternsWith(s, -1, QJsonObject{{QStringLiteral("operations"), QJsonArray{7}}});
  CHECK(added.size() == 2);
  CHECK(cam::patternsWithout(s, 0).isEmpty());
  CHECK(cam::patternsSuppressed(s, 0, true).at(0).toObject().value(QStringLiteral("suppressed")).toBool());
  // Unsuppress takes the mark off a suppressed one.
  QJsonObject off = s;
  off.insert(QStringLiteral("patterns"), cam::patternsSuppressed(s, 0, true));
  CHECK(!cam::patternsSuppressed(off, 0, false).at(0).toObject().contains(QStringLiteral("suppressed")));

  // Out of its pattern: the first or the last only, never the only one.
  CHECK(cam::canLeavePattern(s, 8));
  CHECK(cam::canLeavePattern(s, 10));
  CHECK(!cam::canLeavePattern(s, 9));
  CHECK(!cam::canLeavePattern(s, 7));
  const QJsonArray without = cam::patternsWithoutOperation(s, 8);
  CHECK(without.at(0).toObject().value(QStringLiteral("operations")).toArray() == (QJsonArray{9, 10}));
  QJsonObject one = s;
  one.insert(QStringLiteral("patterns"), QJsonArray{QJsonObject{{QStringLiteral("operations"), QJsonArray{8}}}});
  CHECK(!cam::canLeavePattern(one, 8));
  CHECK(cam::patternsWithoutOperation(one, 8).isEmpty());

  // Skipped Copies typed and shown.
  QString why;
  CHECK((cam::skippedCopies(QStringLiteral(" 5, 3;3 "), &why) == QList<int>{3, 5}) && why.isEmpty());
  CHECK(cam::skippedCopies(QString(), &why).isEmpty() && why.isEmpty());
  CHECK(cam::skippedCopies(QStringLiteral("3, x"), &why).isEmpty() && !why.isEmpty());
  why.clear();
  CHECK(cam::skippedCopies(QStringLiteral("0"), &why).isEmpty() && !why.isEmpty());
  CHECK(cam::skippedCopiesText(QJsonArray{3, 5}) == QStringLiteral("3, 5"));

  // Sort by Tool's words (PT3).
  const auto keptOne = [](int op, int after, const char* why) {
    return QJsonObject{{QStringLiteral("operation"), op},
                       {QStringLiteral("after"), after},
                       {QStringLiteral("why"), QString::fromLatin1(why)}};
  };
  QJsonObject sorted{{QStringLiteral("changed"), true},
                     {QStringLiteral("tool_changes"), 3},
                     {QStringLiteral("tool_changes_before"), 5},
                     {QStringLiteral("kept"), QJsonArray{}}};
  CHECK(cam::sortByToolWords(sorted, s) == QStringLiteral("Sorted by tool: 3 tool changes, was 5."));
  {
    // The time saved (A4): moves only, tool changes not counted.
    QJsonObject timed = sorted;
    timed.insert(QStringLiteral("seconds_before"), 140.4);
    timed.insert(QStringLiteral("seconds_after"), 66.2);
    CHECK(cam::sortByToolWords(timed, s) ==
          QStringLiteral("Sorted by tool: 3 tool changes, was 5. About 1 min 14 s less per run (moves only, tool "
                         "change time not counted)."));
    timed.insert(QStringLiteral("seconds_after"), 140.2);
    CHECK(cam::sortByToolWords(timed, s) == QStringLiteral("Sorted by tool: 3 tool changes, was 5."));
  }
  sorted.insert(QStringLiteral("kept"), QJsonArray{keptOne(10, 8, "cuts_there"), keptOne(9, 7, "rest")});
  CHECK(cam::sortByToolWords(sorted, s) ==
        QStringLiteral("Sorted by tool: 3 tool changes, was 5. Chamfer 1 stays after Contour 1: it cuts where "
                       "Contour 1 cuts. 1 more operation is kept apart from its tool."));
  QJsonObject same{{QStringLiteral("changed"), false},
                   {QStringLiteral("tool_changes"), 1},
                   {QStringLiteral("tool_changes_before"), 1},
                   {QStringLiteral("kept"), QJsonArray{}}};
  CHECK(cam::sortByToolWords(same, s) == QStringLiteral("The operations are in tool order already: 1 tool change."));
  same.insert(QStringLiteral("kept"), QJsonArray{keptOne(10, 9, "manual_code")});
  CHECK(cam::sortByToolWords(same, s) ==
        QStringLiteral("Nothing could move: 1 tool change. Chamfer 1 stays after Drill 1: nothing moves past the "
                       "manual G-code after it."));
  return failures;
}
MITCAD_UNIT_TEST(camPatternsTests);
