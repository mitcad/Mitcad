// SPDX-License-Identifier: MIT
// Curve on Face's insert (mitcad#4145, mitcad#4183): a click on the curve
// between two of its fit points takes the place between them, in the order
// the curve runs through them; a click before the first point, after the
// last or off the curve takes none (a point added at the end then). On a
// face of another component the points and the click are in that
// component's coordinates and the preview's curve in the curve's: Curve on
// Face takes all three into the design through the occurrences they are
// seen at (clickInDesign) before asking, so the insert keeps the order
// there too, where comparing them as they come would miss the curve.
// Also which clicks only choose the face and place no point (mitcad#8105).
#include "UnitTests.hpp"
#include "commands/CurveOnFaceInsert.hpp"
#include "commands/SketchNormal.hpp"

#include <cstdio>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

#include <gp_Pnt.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "curve_on_face_insert.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cmd::clickInDesign;
using mitcad::cmd::fitPointInsertion;

QJsonArray row(double a, double b, double c, double d) {
  QJsonArray values;
  values.append(a);
  values.append(b);
  values.append(c);
  values.append(d);
  return values;
}

QJsonArray rows(const QJsonArray& r0, const QJsonArray& r1, const QJsonArray& r2) {
  QJsonArray matrix;
  matrix.append(r0);
  matrix.append(r1);
  matrix.append(r2);
  matrix.append(row(0, 0, 0, 1));
  return matrix;
}

// Bracket:1 (O1, the face's component) turned a quarter about Z and moved
// 100 along X: its (x, y, z) is the design's (100 - y, x, z). Rail:1 (O2,
// a curve's component) moved 200 along Y.
QJsonArray occurrences() {
  QJsonObject bracket{{QStringLiteral("uid"), QStringLiteral("O1")},
                      {QStringLiteral("component"), QStringLiteral("C1")},
                      {QStringLiteral("world"), rows(row(0, -1, 0, 100), row(1, 0, 0, 0), row(0, 0, 1, 0))},
                      {QStringLiteral("children"), QJsonArray()}};
  QJsonObject rail{{QStringLiteral("uid"), QStringLiteral("O2")},
                   {QStringLiteral("component"), QStringLiteral("C2")},
                   {QStringLiteral("world"), rows(row(1, 0, 0, 0), row(0, 1, 0, 200), row(0, 0, 1, 0))},
                   {QStringLiteral("children"), QJsonArray()}};
  QJsonArray top;
  top.append(bracket);
  top.append(rail);
  return top;
}

// Points of the component seen at `path` in the design.
std::vector<gp_Pnt> inDesign(const std::vector<gp_Pnt>& points, const QJsonArray& tree, const QString& path) {
  std::vector<gp_Pnt> moved;
  for (const gp_Pnt& p : points) {
    const std::optional<gp_Pnt> seen = clickInDesign({p.X(), p.Y(), p.Z()}, tree, path);
    if (seen) {
      moved.push_back(*seen);
    }
  }
  return moved;
}

// On a face of the curve's own component: all in one frame.
void ownFaceTests() {
  const std::vector<gp_Pnt> curve = {gp_Pnt(20, 10, 20), gp_Pnt(35, 20, 20), gp_Pnt(50, 30, 20)};
  const std::vector<gp_Pnt> two = {gp_Pnt(20, 10, 20), gp_Pnt(50, 30, 20)};
  // Half way along: point 2 of 3.
  CHECK(fitPointInsertion(curve, two, gp_Pnt(35, 20, 20), 0.5) == std::optional<std::size_t>(1));
  // Between the second and the third of three: the third place.
  const std::vector<gp_Pnt> three = {gp_Pnt(20, 10, 20), gp_Pnt(35, 20, 20), gp_Pnt(50, 30, 20)};
  CHECK(fitPointInsertion(curve, three, gp_Pnt(42.5, 25, 20), 0.5) == std::optional<std::size_t>(2));
  CHECK(fitPointInsertion(curve, three, gp_Pnt(27.5, 15, 20), 0.5) == std::optional<std::size_t>(1));
  // Off the curve, beyond its ends, or with too few points: none.
  CHECK(!fitPointInsertion(curve, two, gp_Pnt(35, 30, 20), 0.5));
  CHECK(!fitPointInsertion(curve, two, gp_Pnt(20, 10, 20), 0.5));
  const std::vector<gp_Pnt> longer = {gp_Pnt(20, 10, 20), gp_Pnt(50, 30, 20), gp_Pnt(65, 40, 20)};
  CHECK(!fitPointInsertion(longer, two, gp_Pnt(57.5, 35, 20), 0.5)); // on it, after the last point
  CHECK(!fitPointInsertion(curve, {gp_Pnt(20, 10, 20)}, gp_Pnt(35, 20, 20), 0.5));
  CHECK(!fitPointInsertion({gp_Pnt(20, 10, 20)}, two, gp_Pnt(35, 20, 20), 0.5));
}

// On a face of another component (mitcad#4183): the points and the click
// in Bracket's coordinates, the curve in the root's or in Rail's.
void linkedFaceTests() {
  const QJsonArray tree = occurrences();
  const std::vector<gp_Pnt> points = {gp_Pnt(20, 10, 20), gp_Pnt(35, 20, 20), gp_Pnt(50, 30, 20)};
  const gp_Pnt click(42.5, 25, 20); // between the second and the third, on Bracket's top
  // The root's curve through them: in the design, (90, 20), (80, 35), (70, 50).
  const std::vector<gp_Pnt> rootCurve = {gp_Pnt(90, 20, 20), gp_Pnt(80, 35, 20), gp_Pnt(70, 50, 20)};
  const std::vector<gp_Pnt> taken = inDesign(points, tree, QStringLiteral("O1"));
  const std::vector<gp_Pnt> clicked = inDesign({click}, tree, QStringLiteral("O1"));
  CHECK(taken.size() == 3 && clicked.size() == 1);
  if (taken.size() == 3 && clicked.size() == 1) {
    CHECK(fitPointInsertion(rootCurve, taken, clicked.front(), 0.5) == std::optional<std::size_t>(2));
    // Before the second point: the second place.
    const std::vector<gp_Pnt> early = inDesign({gp_Pnt(27.5, 15, 20)}, tree, QStringLiteral("O1"));
    CHECK(early.size() == 1 &&
          fitPointInsertion(rootCurve, taken, early.front(), 0.5) == std::optional<std::size_t>(1));
  }
  // Compared as they come, the click is nowhere near the root's curve:
  // what added the point at the end before mitcad#4183.
  CHECK(!fitPointInsertion(rootCurve, points, click, 0.5));
  // A curve of Rail (seen at O2): its preview in Rail's coordinates, 200
  // along -Y of the design's, taken into the design too.
  const std::vector<gp_Pnt> railCurve = {gp_Pnt(90, -180, 20), gp_Pnt(80, -165, 20), gp_Pnt(70, -150, 20)};
  const std::vector<gp_Pnt> railSeen = inDesign(railCurve, tree, QStringLiteral("O2"));
  CHECK(railSeen.size() == 3);
  if (railSeen.size() == 3 && taken.size() == 3 && clicked.size() == 1) {
    CHECK(fitPointInsertion(railSeen, taken, clicked.front(), 0.5) == std::optional<std::size_t>(2));
  }
}

// A click only chooses its face when no face of that body, as seen at that
// occurrence, was chosen before it (mitcad#8105).
void faceOnlyTests() {
  using mitcad::Selection;
  using mitcad::SelectionItem;
  using mitcad::SelectKind;
  using mitcad::cmd::picksFaceOnly;
  const auto face = [](const QString& body, const QString& name, const QString& occurrence) {
    return SelectionItem{SelectKind::Face, body, name, QString(), occurrence};
  };
  const QString body = QStringLiteral("F2.b0");
  const QString top = QStringLiteral("F2:end");
  const SelectionItem chosen = face(body, top, QStringLiteral("O1"));
  CHECK(picksFaceOnly({}, chosen));                                                  // the first click, or Face cleared
  CHECK(!picksFaceOnly({chosen}, chosen));                                           // chosen or selected before: a point
  CHECK(!picksFaceOnly({chosen}, face(body, QStringLiteral("F2:side"), QStringLiteral("O1")))); // a neighbour
  CHECK(picksFaceOnly({chosen}, face(QStringLiteral("F3.b0"), top, QStringLiteral("O1"))));     // another body
  CHECK(picksFaceOnly({chosen}, face(body, top, QStringLiteral("O2"))));             // another occurrence
}

} // namespace

int curveOnFaceInsertTests() {
  failures = 0;
  faceOnlyTests();
  ownFaceTests();
  linkedFaceTests();
  if (failures == 0) {
    std::printf("curve on face insert tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(curveOnFaceInsertTests);
