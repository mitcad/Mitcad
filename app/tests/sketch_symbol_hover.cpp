// SPDX-License-Identifier: MIT
// The geometry of a hovered constraint symbol (mitcad#5820, GitHub
// mitcad/Mitcad#1821): the reported case (a circle tangent to a vertical
// line, a diagonal across that line and one point held on both lines by
// two Coincident constraints) shows for either Tangent symbol the circle
// and the line, for Vertical the line alone and for each Coincident the
// point and its own line, never the union of the point's relations; a Fix
// symbol shows its entity, a joint's symbol the shared point and the curves
// that meet there; an equal spacing its anchors; a control polygon segment
// its two control points, not the whole spline; nothing for a dimension,
// an unknown id, a free entity's id or what the sketch lacks.
// A Tangent between two curves (mitcad#5894, GitHub mitcad/Mitcad#1839):
// a slot's end arc tangent to a vertical construction line and to a bottom
// line, in either order of creation, and a circle with two lines tangent
// to it; each Tangent names its own two curves for a symbol beside each
// (tangentPairCurves) and its hover shows that pair alone, not the arc's
// other tangency; a Tangent at a point, a handle's, a Smooth or one of a
// curve the sketch lacks has no such pair.
// Horizontal and Vertical between a point and the tip of a spline's tangent
// handle (mitcad#6707): a symbol at each of the two, the tip by its handle's
// id, not at the spline and its fit point; any other constraint at its refs;
// a Coincident of a tip says that it holds one.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"
#include "sketch/SymbolHover.hpp"

#include <cstdio>
#include <initializer_list>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_symbol_hover.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

QStringList listOf(std::initializer_list<const char*> list) {
  QStringList ids;
  for (const char* id : list) {
    ids << QString::fromLatin1(id);
  }
  return ids;
}

PointData point(const char* id, bool fixed = false) {
  PointData p;
  p.id = QString::fromLatin1(id);
  p.fixed = fixed;
  return p;
}

CurveData curve(const char* id, const char* type, bool fixed = false) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QString::fromLatin1(type);
  c.fixed = fixed;
  return c;
}

ConstraintData constraint(const char* id, const char* type, std::initializer_list<const char*> refs,
                          const QJsonObject& json = QJsonObject()) {
  ConstraintData k;
  k.id = QString::fromLatin1(id);
  k.type = QString::fromLatin1(type);
  k.refs = listOf(refs);
  k.json = json;
  return k;
}

DimensionData dimension(const char* id, const char* type, std::initializer_list<const char*> refs) {
  DimensionData d;
  d.id = QString::fromLatin1(id);
  d.type = QString::fromLatin1(type);
  d.refs = listOf(refs);
  return d;
}

QStringList of(const SketchModel& model, const char* symbol) {
  return symbolParticipants(model, QString::fromLatin1(symbol));
}

// The reported case: the vertical line c5 (p3 to p4) with Vertical k12,
// the circle c7 (centre p6) tangent to it (k13), the diagonal c10 (p8 to
// p9) across it and the point p11 on both lines (Coincident k14 with c5,
// k15 with c10). Also: the fixed point p1 and the fixed line c16 (p17 to
// p18, both ends free), the joint at p20 where c21 and c22 meet, an equal
// spacing k23 of p3, p11 and p8, the spline c30 with the control points
// p31 to p33, Parallel k34 between its segment p31-p32 and c5, Tangent k35
// on its handle at p32, Parallel k36 of the spline itself and of its
// segment, Coincident k37 naming a curve the sketch lacks, and c5's length
// k40.
SketchModel sketch() {
  SketchModel model;
  model.points = {point("p1", true), point("p3"),  point("p4"),  point("p6"),  point("p8"),  point("p9"),
                  point("p11"),      point("p17"), point("p18"), point("p20"), point("p31"), point("p32"),
                  point("p33")};
  model.curves = {curve("c5", "line"),        curve("c7", "circle"), curve("c10", "line"), curve("c16", "line", true),
                  curve("c21", "line"),       curve("c22", "line"),  curve("c30", "spline")};
  JointData joint;
  joint.id = QStringLiteral("p20");
  joint.curves = listOf({"c21", "c22"});
  model.joints = {joint};
  QJsonObject segment;
  segment.insert(QStringLiteral("segment"), QStringLiteral("c30:p31-p32"));
  segment.insert(QStringLiteral("to"), QStringLiteral("c5"));
  QJsonObject handle;
  handle.insert(QStringLiteral("handle"), QStringLiteral("c30:p32:after"));
  handle.insert(QStringLiteral("to"), QStringLiteral("c5"));
  QJsonObject both;
  both.insert(QStringLiteral("curve"), QStringLiteral("c30"));
  both.insert(QStringLiteral("segment"), QStringLiteral("c30:p31-p32"));
  model.constraints = {constraint("k12", "vertical", {"c5"}),
                       constraint("k13", "tangent", {"c7", "c5"}),
                       constraint("k14", "coincident", {"p11", "c5"}),
                       constraint("k15", "coincident", {"p11", "c10"}),
                       constraint("k23", "equal_spacing", {"p3", "p11", "p8"}),
                       constraint("k34", "parallel", {"c30", "p31", "p32", "c5"}, segment),
                       constraint("k35", "tangent", {"c30", "p32", "c5"}, handle),
                       constraint("k36", "parallel", {"c30", "c30", "p31", "p32"}, both),
                       constraint("k37", "coincident", {"p11", "c99"})};
  model.dimensions = {dimension("k40", "length", {"c5"})};
  return model;
}

// The pair a constraint of `model` shows a symbol beside each of; empty
// for an unknown id.
QStringList pairOf(const SketchModel& model, const char* id) {
  for (const ConstraintData& k : model.constraints) {
    if (k.id == QString::fromLatin1(id)) {
      return tangentPairCurves(model, k);
    }
  }
  return {};
}

// GitHub mitcad/Mitcad#1839: a slot's end arc c41 (centre p40, ends p42
// and p43), the vertical construction line c46 (p44 to p45) at its left
// and the bottom line c49 (p47 to p48) under it; Tangent k50 of the arc
// and the vertical line and k51 of the arc and the bottom line, with no
// shared ends; created the other way round when `verticalFirst` is false
// (k50 the bottom line's, k51 the vertical line's). Also: a Tangent at a
// point (k52, `at` p43), a Smooth (k53) and a Tangent naming a curve the
// sketch lacks (k54), which have no pair, and an inactive Tangent (k55)
// of the arc and the bottom line, which has.
void slotTangents(bool verticalFirst) {
  SketchModel model;
  model.points = {point("p40"), point("p42"), point("p43"), point("p44"),
                  point("p45"), point("p47"), point("p48")};
  CurveData arc = curve("c41", "arc");
  arc.center = QStringLiteral("p40");
  arc.start = QStringLiteral("p42");
  arc.end = QStringLiteral("p43");
  CurveData vertical = curve("c46", "line");
  vertical.reference = true;
  model.curves = {arc, vertical, curve("c49", "line")};
  QJsonObject at;
  at.insert(QStringLiteral("at"), QStringLiteral("p43"));
  ConstraintData inactive = constraint("k55", "tangent", {"c41", "c49"});
  inactive.active = false;
  const char* first = verticalFirst ? "c46" : "c49";
  const char* second = verticalFirst ? "c49" : "c46";
  model.constraints = {constraint("k50", "tangent", {"c41", first}),
                       constraint("k51", "tangent", {second, "c41"}),
                       constraint("k52", "tangent", {"c41", "c49", "p43"}, at),
                       constraint("k53", "smooth", {"c41", "c49"}),
                       constraint("k54", "tangent", {"c41", "c99"}),
                       inactive};
  // Each Tangent: its own two curves, in its definition's order, so that
  // the arc shows two symbols (one of each) and each line one; the later
  // Tangent keeps its symbol beside the arc that already shows the
  // earlier one's.
  CHECK(pairOf(model, "k50") == (QStringList{QStringLiteral("c41"), QString::fromLatin1(first)}));
  CHECK(pairOf(model, "k51") == (QStringList{QString::fromLatin1(second), QStringLiteral("c41")}));
  CHECK(pairOf(model, "k55") == listOf({"c41", "c49"}));
  // Hovering either symbol of a pair shows that pair's curves alone, not
  // the arc's other tangency.
  CHECK(of(model, "k50") == (QStringList{QStringLiteral("c41"), QString::fromLatin1(first)}));
  CHECK(of(model, "k51") == (QStringList{QString::fromLatin1(second), QStringLiteral("c41")}));
  // No pair: at a point (its symbol beside the point), a Smooth, a curve
  // the sketch lacks, an unknown id.
  CHECK(pairOf(model, "k52").isEmpty());
  CHECK(pairOf(model, "k53").isEmpty());
  CHECK(pairOf(model, "k54").isEmpty());
  CHECK(pairOf(model, "k99").isEmpty());
  // A curve tangent to itself has no pair either.
  model.constraints.push_back(constraint("k56", "tangent", {"c41", "c41"}));
  CHECK(pairOf(model, "k56").isEmpty());
}

// Two lines tangent to one circle: the circle c61 (centre p60), the lines
// c64 (p62 to p63) and c67 (p65 to p66), Tangent k68 with the first and
// k69 with the second. The circle shows a symbol of each.
void circleTangents() {
  SketchModel model;
  model.points = {point("p60"), point("p62"), point("p63"), point("p65"), point("p66")};
  model.curves = {curve("c61", "circle"), curve("c64", "line"), curve("c67", "line")};
  model.constraints = {constraint("k68", "tangent", {"c64", "c61"}),
                       constraint("k69", "tangent", {"c61", "c67"})};
  CHECK(pairOf(model, "k68") == listOf({"c64", "c61"}));
  CHECK(pairOf(model, "k69") == listOf({"c61", "c67"}));
  CHECK(of(model, "k68") == listOf({"c64", "c61"}));
  CHECK(of(model, "k69") == listOf({"c61", "c67"}));
}

void reported() {
  const SketchModel model = sketch();
  // Tangent: the circle and the vertical line together, whichever of its
  // two symbols is hovered (both are picked by the constraint's id).
  CHECK(of(model, "k13") == listOf({"c7", "c5"}));
  // Vertical: only the vertical line.
  CHECK(of(model, "k12") == listOf({"c5"}));
  // Each Coincident: the crossing point and its own line, not the other
  // line the point is also held on.
  CHECK(of(model, "k14") == listOf({"p11", "c5"}));
  CHECK(of(model, "k15") == listOf({"p11", "c10"}));
  // The circle's Tangent with the vertical line: a symbol beside each.
  CHECK(tangentPairCurves(model, model.constraints.at(1)) == listOf({"c7", "c5"}));
  // A spline handle's Tangent (k35) has none of its own pair.
  CHECK(tangentPairCurves(model, model.constraints.at(6)).isEmpty());
  slotTangents(true);
  slotTangents(false);
  circleTangents();
}

void fixedAndJoints() {
  const SketchModel model = sketch();
  // A Fix symbol is picked by its entity's id: the entity alone.
  CHECK(of(model, "p1") == listOf({"p1"}));
  CHECK(of(model, "c16") == listOf({"c16"}));
  // A free point or curve has no Fix symbol: nothing.
  CHECK(of(model, "p3").isEmpty());
  CHECK(of(model, "c5").isEmpty());
  // A joint: the shared point and the curves that meet there.
  CHECK(of(model, "joint:p20") == listOf({"p20", "c21", "c22"}));
  CHECK(of(model, "joint:p3").isEmpty());
  CHECK(of(model, "joint:").isEmpty());
}

void otherRelations() {
  const SketchModel model = sketch();
  // An equal spacing: its anchors in their order.
  CHECK(of(model, "k23") == listOf({"p3", "p11", "p8"}));
  // A control polygon segment: its two control points (the segment's own
  // cue stands for it), not the whole spline.
  CHECK(of(model, "k34") == listOf({"p31", "p32", "c5"}));
  // A tangent handle: the spline and its fit point.
  CHECK(of(model, "k35") == listOf({"c30", "p32", "c5"}));
  // The spline named by a field of its own stays.
  CHECK(of(model, "k36") == listOf({"c30", "p31", "p32"}));
  // What the sketch lacks is left out.
  CHECK(of(model, "k37") == listOf({"p11"}));
}

void handleTips() {
  QJsonObject level;
  level.insert(QStringLiteral("a"), QStringLiteral("p3"));
  level.insert(QStringLiteral("b"), QStringLiteral("c30:p32:after"));
  const ConstraintData tip = constraint("k60", "horizontal_points", {"p3", "c30", "p32"}, level);
  CHECK(symbolPlaces(tip) == listOf({"p3", "c30:p32:after"}));
  CHECK(!tip.holdsTip());
  QJsonObject points;
  points.insert(QStringLiteral("a"), QStringLiteral("p3"));
  points.insert(QStringLiteral("b"), QStringLiteral("p4"));
  CHECK(symbolPlaces(constraint("k61", "vertical_points", {"p3", "p4"}, points)) == listOf({"p3", "p4"}));
  CHECK(symbolPlaces(constraint("k62", "parallel", {"c5", "c10"})) == listOf({"c5", "c10"}));
  QJsonObject held;
  held.insert(QStringLiteral("point"), QStringLiteral("p11"));
  held.insert(QStringLiteral("entity"), QStringLiteral("c30:p32:before"));
  CHECK(constraint("k63", "coincident", {"p11", "c30", "p32"}, held).holdsTip());
  held.insert(QStringLiteral("entity"), QStringLiteral("c5"));
  CHECK(!constraint("k64", "coincident", {"p11", "c5"}, held).holdsTip());
}

void nothing() {
  const SketchModel model = sketch();
  // A dimension's value is not a symbol: nothing (its hover is as it was).
  CHECK(of(model, "k40").isEmpty());
  CHECK(of(model, "k99").isEmpty());
  CHECK(of(model, "").isEmpty());
  CHECK(symbolParticipants(SketchModel(), QStringLiteral("k12")).isEmpty());
}

} // namespace

int sketchSymbolHoverTests() {
  failures = 0;
  reported();
  fixedAndJoints();
  otherRelations();
  handleTips();
  nothing();
  return failures;
}

MITCAD_UNIT_TEST(sketchSymbolHoverTests);
