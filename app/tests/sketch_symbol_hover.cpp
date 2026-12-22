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
  nothing();
  return failures;
}

MITCAD_UNIT_TEST(sketchSymbolHoverTests);
