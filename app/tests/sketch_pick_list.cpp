// SPDX-License-Identifier: MIT
// Which curves the pick list of sketch editing lists (mitcad#2957, GitHub
// mitcad/Mitcad#966, sketch/SketchPickList): a press held still on a
// construction line drawn along a projected edge, or on an ordinary line
// over a construction line, lists both, each once, nearest first and in the
// sketch's order where they are equally near; the selection filter's rules
// leave out what a click could not take; a lone curve opens no list; the
// lines standing for the sketch's axes are never listed. Which curves read
// as projected in the rows' words.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"
#include "sketch/SketchPickList.hpp"

#include <cstdio>
#include <initializer_list>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_pick_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

CurveData line(const char* id, V2 a, V2 b) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.curve = Curve2::line(a, b);
  return c;
}

QStringList ids(std::initializer_list<const char*> names) {
  QStringList list;
  for (const char* name : names) {
    list << QString::fromLatin1(name);
  }
  return list;
}

// The reported case and the ordinary line over a construction line:
// - c1 from (0, 0) to (40, 0): a projected straight edge (reference);
// - c2 from (10, 0) to (30, 0): a construction line drawn along part of it;
// - c3 from (10, 20) to (30, 20): a construction line;
// - c4 from (5, 20) to (35, 20): an ordinary line over all of c3;
// - c5 from (0, 1) to (40, 1): an ordinary line 1 mm above c1, listed by a
//   projection without the reference flag;
// - c6: the line standing for the sketch's x axis, along c1;
// - c7: a circle far away.
SketchModel reported() {
  SketchModel model;
  model.uid = QStringLiteral("F3");
  CurveData projected = line("c1", V2{0, 0}, V2{40, 0});
  projected.reference = true;
  projected.fixed = true;
  CurveData along = line("c2", V2{10, 0}, V2{30, 0});
  along.construction = true;
  CurveData construction = line("c3", V2{10, 20}, V2{30, 20});
  construction.construction = true;
  CurveData axis = line("c6", V2{0, 0}, V2{100, 0});
  axis.axis = QStringLiteral("x");
  CurveData circle;
  circle.id = QStringLiteral("c7");
  circle.type = QStringLiteral("circle");
  circle.curve = Curve2::circle(V2{100, 100}, 5.0);
  model.curves = {projected, along, construction, line("c4", V2{5, 20}, V2{35, 20}),
                  line("c5", V2{0, 1}, V2{40, 1}), axis, circle};
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F2:import(5)|F2:import(7)}");
  unflagged.entities = {QStringLiteral("c5")};
  model.projections.push_back(unflagged);
  return model;
}

bool anyCurve(const CurveData&) { return true; }

} // namespace

int sketchPickListTests() {
  failures = 0;
  const SketchModel model = reported();
  // 0.1 mm a pixel: c5 lies 10 pixels from c1, out of reach (6 pixels).
  constexpr double kPixel = 0.1;
  constexpr double kReach = 6.0;

  // Held on the shared part, away from the ends: the projected edge and
  // the construction line, equally near, in the sketch's order; not the
  // axis line on top of them.
  const QStringList shared = curvesUnder(model, V2{20, 0}, kPixel, kReach, anyCurve);
  CHECK(shared == ids({"c1", "c2"}));
  CHECK(pickListOffered(shared));
  // A little off the line, both still at the same distance (3 pixels).
  CHECK(curvesUnder(model, V2{20, 0.3}, kPixel, kReach, anyCurve) == ids({"c1", "c2"}));
  // Where only the projected edge lies: one curve, no list.
  const QStringList alone = curvesUnder(model, V2{35, 0}, kPixel, kReach, anyCurve);
  CHECK(alone == ids({"c1"}));
  CHECK(!pickListOffered(alone));
  // The ordinary line over the construction line: both.
  CHECK(curvesUnder(model, V2{20, 20}, kPixel, kReach, anyCurve) == ids({"c3", "c4"}));

  // Nearest first: between c1 and c5, nearer c5 (2 pixels against 8, out
  // of reach), nearer c1 (4.5 against 5.5 pixels), nearer c5 again (4.5
  // against 5.5 pixels).
  CHECK(curvesUnder(model, V2{35, 0.8}, kPixel, kReach, anyCurve) == ids({"c5"}));
  CHECK(curvesUnder(model, V2{35, 0.45}, kPixel, kReach, anyCurve) == ids({"c1", "c5"}));
  CHECK(curvesUnder(model, V2{35, 0.55}, kPixel, kReach, anyCurve) == ids({"c5", "c1"}));
  // Equally near (5 pixels each): the sketch's order.
  CHECK(curvesUnder(model, V2{35, 0.5}, kPixel, kReach, anyCurve) == ids({"c1", "c5"}));

  // The selection filter: a filter that takes no projected geometry leaves
  // the construction line alone on the shared part, so no list opens.
  const auto noProjected = [&model](const CurveData& curve) { return !projectedCurve(model, curve); };
  const QStringList filtered = curvesUnder(model, V2{20, 0}, kPixel, kReach, noProjected);
  CHECK(filtered == ids({"c2"}));
  CHECK(!pickListOffered(filtered));
  // One that takes only construction geometry: c3 over c4 alone too.
  const auto constructionOnly = [](const CurveData& curve) { return curve.construction; };
  CHECK(curvesUnder(model, V2{20, 20}, kPixel, kReach, constructionOnly) == ids({"c3"}));
  // One that takes nothing: nothing.
  CHECK(curvesUnder(model, V2{20, 0}, kPixel, kReach, [](const CurveData&) { return false; }).isEmpty());

  // Nothing under an empty place, nor without a pixel size.
  CHECK(curvesUnder(model, V2{60, 60}, kPixel, kReach, anyCurve).isEmpty());
  CHECK(curvesUnder(model, V2{20, 0}, 0.0, kReach, anyCurve).isEmpty());
  // Zoomed out (1 mm a pixel) c5 is in reach on the shared part too.
  CHECK(curvesUnder(model, V2{20, 0}, 1.0, kReach, anyCurve) == ids({"c1", "c2", "c5"}));

  // Each curve once, also when the sketch lists it twice.
  SketchModel twice = model;
  twice.curves.push_back(twice.curves.front());
  CHECK(curvesUnder(twice, V2{20, 0}, kPixel, kReach, anyCurve) == ids({"c1", "c2"}));

  // Projected in the rows' words: the reference edge and the curve a
  // projection lists; not the construction or the ordinary lines.
  CHECK(projectedCurve(model, model.curves[0]));
  CHECK(projectedCurve(model, model.curves[4]));
  CHECK(!projectedCurve(model, model.curves[1]));
  CHECK(!projectedCurve(model, model.curves[2]));
  CHECK(!projectedCurve(model, model.curves[3]));
  return failures;
}

MITCAD_UNIT_TEST(sketchPickListTests);
