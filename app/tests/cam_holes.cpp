// SPDX-License-Identifier: MIT
// Hole Selection on Drill in the app (H1b, cam/CamHoles.hpp): the Drill
// panel's line about the holes a drilling drills, from cam_holes.
#include "UnitTests.hpp"
#include "cam/CamHoles.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_holes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace cam = mitcad::cam;

const QString kMm = QStringLiteral("mm");
const QString kIn = QStringLiteral("in");

QJsonObject answer(const QJsonArray& picked, const QJsonArray& added) {
  QJsonArray holes;
  for (double d : {4.0, 5.0, 5.0, 6.0}) {
    holes.append(QJsonObject{{QStringLiteral("diameter"), d}});
  }
  return QJsonObject{{QStringLiteral("holes"), holes},
                     {QStringLiteral("drilled"),
                      QJsonObject{{QStringLiteral("picked"), picked}, {QStringLiteral("added"), added}}}};
}

} // namespace

int camHolesTests() {
  const auto mm = [](double d) { return QString::number(d); };
  CHECK(cam::holeSelectionWords(answer({1}, {2}), mm, kMm) == QStringLiteral("2 holes: 1 picked, 1 found, Ø5"));
  CHECK(cam::holeSelectionWords(answer({}, {0, 1, 2, 3}), mm, kMm) ==
        QStringLiteral("4 holes found: Ø4, Ø5 and Ø6"));
  CHECK(cam::holeSelectionWords(answer({}, {3}), mm, kMm) == QStringLiteral("1 hole found: Ø6"));
  CHECK(cam::holeSelectionWords(answer({1}, {}), mm, kMm) == QStringLiteral("No more holes found: 1 picked, Ø5"));
  CHECK(cam::holeSelectionWords(answer({}, {}), mm, kMm) == QStringLiteral("No holes found"));
  // Tapped holes beside a plain one of the same bore (H1c).
  QJsonObject tapped = answer({}, {1, 2, 3});
  QJsonArray holes = tapped.value(QStringLiteral("holes")).toArray();
  QJsonObject m6 = holes.at(2).toObject();
  m6.insert(QStringLiteral("thread"), QJsonObject{{QStringLiteral("designation"), QStringLiteral("M6x1 - 6H")}});
  holes.replace(2, m6);
  tapped.insert(QStringLiteral("holes"), holes);
  CHECK(cam::holeSelectionWords(tapped, mm, kMm) == QStringLiteral("3 holes found: Ø5, Ø5 (M6x1 - 6H) and Ø6"));
  // Inches as the design shows them.
  const auto inch = [](double d) { return QString::number(d / 25.4, 'f', 3); };
  CHECK(cam::holeSelectionWords(answer({}, {3}), inch, kIn) == QStringLiteral("1 hole found: Ø0.236"));
  QJsonObject refused{{QStringLiteral("drilled"), QJsonObject{{QStringLiteral("error"), QStringLiteral("Pick one.")}}}};
  CHECK(cam::holeSelectionWords(refused, mm, kMm) == QStringLiteral("Pick one."));
  // A found hole too shallow (mitcad#6495): its depth in the design's unit
  // with a nonbreaking space before it (mitcad#6662), without the place and
  // the coordinates the refusal carries for agents.
  const QString words = QStringLiteral(
      "Hole Selection found a hole %1 deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set the "
      "Bottom.");
  const QString place = QStringLiteral("\n[placed: {\"detail\":\"Hole Selection found a hole 6.35 mm deep at X45 Y30\","
                                       "\"places\":[{\"kind\":\"point\",\"at\":[45,30,10]}]}]");
  const QString inMm = words.arg(QStringLiteral("6.35 mm"));
  const QJsonObject shallow{
      {QStringLiteral("drilled"), QJsonObject{{QStringLiteral("error"), QString(inMm + place)}}}};
  CHECK(cam::holeSelectionWords(shallow, mm, kMm) == words.arg(QStringLiteral("6.35\u00a0mm")));
  CHECK(cam::holeSelectionWords(shallow, inch, kIn) == words.arg(QStringLiteral("0.25\u00a0in")));
  // The holes lit in the view (A3): a counterbored hole by its top step,
  // a boss and a hole under a ledge left out, groups and drilled marked.
  {
    const auto hole = [](int id, const char* kind, double x, double d, QJsonValue open) {
      return QJsonObject{{QStringLiteral("id"), id},
                         {QStringLiteral("kind"), QString::fromLatin1(kind)},
                         {QStringLiteral("center"), QJsonArray{x, 10.0}},
                         {QStringLiteral("diameter"), d},
                         {QStringLiteral("top"), 0.0},
                         {QStringLiteral("open"), open}};
    };
    QJsonObject counterbored = hole(1, "hole", 20.0, 5.0, true);
    counterbored.insert(QStringLiteral("steps"),
                        QJsonArray{QJsonObject{{QStringLiteral("diameter"), 9.0}},
                                   QJsonObject{{QStringLiteral("diameter"), 5.0}}});
    const QJsonObject marked{
        {QStringLiteral("holes"), QJsonArray{hole(0, "hole", 0.0, 5.0, true), counterbored,
                                             hole(2, "hole", 40.0, 5.0, false), hole(3, "boss", 60.0, 8.0, true),
                                             hole(4, "hole", 80.0, 6.0, QJsonValue())}},
        {QStringLiteral("groups"),
         QJsonArray{QJsonObject{{QStringLiteral("holes"), QJsonArray{0, 2}}},
                    QJsonObject{{QStringLiteral("holes"), QJsonArray{1}}},
                    QJsonObject{{QStringLiteral("holes"), QJsonArray{4}}}}},
        {QStringLiteral("drilled"),
         QJsonObject{{QStringLiteral("picked"), QJsonArray{0}}, {QStringLiteral("added"), QJsonArray{4}}}}};
    const std::vector<cam::HoleMark> marks = cam::holeMarks(marked);
    CHECK(marks.size() == 3);
    if (marks.size() == 3) {
      CHECK(marks[0].x == 0.0 && marks[0].radius == 2.5 && marks[0].group == 0 && marks[0].drilled);
      CHECK(marks[1].x == 20.0 && marks[1].radius == 4.5 && marks[1].group == 1 && !marks[1].drilled);
      CHECK(marks[2].x == 80.0 && marks[2].group == 2 && marks[2].drilled);
    }
    CHECK(cam::holeMarks(QJsonObject{}).empty());
  }
  return failures;
}
MITCAD_UNIT_TEST(camHolesTests);
