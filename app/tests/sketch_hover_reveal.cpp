// SPDX-License-Identifier: MIT
// The constraints and dimensions a sketch curve or point shows while the
// pointer rests on it (mitcad#3205, GitHub mitcad/Mitcad#782): those that
// refer to it, a relation shared with another curve or point included, and
// its Fix symbol when it is fixed; nothing of an unrelated one and nothing
// for an id the sketch lacks. And Hide/Show Constraints and Dimensions in
// all four starting combinations of Show dimensions and Show constraints.
// And the step list's reveal of a hidden constraint (mitcad#3647, GitHub
// mitcad/Mitcad#1241): a step of one constraint or a constraint's row
// reveals it, a step of several items or a geometry row nothing; the hover
// and the selection keep it each on its own, and a deletion ends both.
#include "UnitTests.hpp"
#include "sketch/HoverReveal.hpp"
#include "sketch/SketchModel.hpp"

#include <cstdio>
#include <initializer_list>

#include <QSet>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_hover_reveal.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

QSet<QString> ids(std::initializer_list<const char*> list) {
  QSet<QString> set;
  for (const char* id : list) {
    set.insert(QString::fromLatin1(id));
  }
  return set;
}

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

CurveData line(const char* id, const char* start, const char* end, bool fixed = false) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.start = QString::fromLatin1(start);
  c.end = QString::fromLatin1(end);
  c.fixed = fixed;
  return c;
}

ConstraintData constraint(const char* id, const char* type, std::initializer_list<const char*> refs) {
  ConstraintData k;
  k.id = QString::fromLatin1(id);
  k.type = QString::fromLatin1(type);
  k.refs = listOf(refs);
  return k;
}

DimensionData dimension(const char* id, const char* type, std::initializer_list<const char*> refs) {
  DimensionData d;
  d.id = QString::fromLatin1(id);
  d.type = QString::fromLatin1(type);
  d.refs = listOf(refs);
  return d;
}

// Two lines c3 (p1 to p2) and c6 (p4 to p5), a fixed point p7 and a fixed
// line c10 (p8 to p9): c3 horizontal (k11), c6 parallel to c3 (k12), p7 on
// c6 (k13), p4 and p7 level (k14); c3's length (k15), p1 to p7 (k16), c6's
// length (k17).
SketchModel sketch() {
  SketchModel model;
  model.points = {point("p1"), point("p2"), point("p4"), point("p5"), point("p7", true), point("p8"), point("p9")};
  model.curves = {line("c3", "p1", "p2"), line("c6", "p4", "p5"), line("c10", "p8", "p9", true)};
  model.constraints = {constraint("k11", "horizontal", {"c3"}), constraint("k12", "parallel", {"c6", "c3"}),
                       constraint("k13", "coincident", {"p7", "c6"}), constraint("k14", "horizontal_points", {"p4", "p7"})};
  model.dimensions = {dimension("k15", "length", {"c3"}), dimension("k16", "distance", {"p1", "p7"}),
                      dimension("k17", "length", {"c6"})};
  return model;
}

void curves() {
  const SketchModel model = sketch();
  // A curve: its own constraints and dimensions, the parallel it shares
  // with c6 among them; nothing of c6's own or of the points.
  const QSet<QString> c3 = relatedAnnotations(model, QStringLiteral("c3"));
  CHECK(c3 == ids({"k11", "k12", "k15"}));
  CHECK(relatedConstraintIds(model, QStringLiteral("c3"), c3) == listOf({"k11", "k12"}));
  CHECK(relatedDimensionIds(model, c3) == listOf({"k15"}));
  // The other side of the shared parallel, with its own coincidence.
  const QSet<QString> c6 = relatedAnnotations(model, QStringLiteral("c6"));
  CHECK(c6 == ids({"k12", "k13", "k17"}));
  CHECK(relatedConstraintIds(model, QStringLiteral("c6"), c6) == listOf({"k12", "k13"}));
  CHECK(relatedDimensionIds(model, c6) == listOf({"k17"}));
  // A fixed curve: its Fix symbol by its own id, nothing else.
  const QSet<QString> c10 = relatedAnnotations(model, QStringLiteral("c10"));
  CHECK(c10 == ids({"c10"}));
  CHECK(relatedConstraintIds(model, QStringLiteral("c10"), c10) == listOf({"fix"}));
  CHECK(relatedDimensionIds(model, c10).isEmpty());
}

void points() {
  const SketchModel model = sketch();
  // A fixed point: its Fix symbol, the coincidence and the level relation
  // it shares, and the distance from p1.
  const QSet<QString> p7 = relatedAnnotations(model, QStringLiteral("p7"));
  CHECK(p7 == ids({"p7", "k13", "k14", "k16"}));
  CHECK(relatedConstraintIds(model, QStringLiteral("p7"), p7) == listOf({"fix", "k13", "k14"}));
  CHECK(relatedDimensionIds(model, p7) == listOf({"k16"}));
  // A line's end: what refers to the point itself, not its line's.
  const QSet<QString> p1 = relatedAnnotations(model, QStringLiteral("p1"));
  CHECK(p1 == ids({"k16"}));
  CHECK(relatedConstraintIds(model, QStringLiteral("p1"), p1).isEmpty());
  CHECK(relatedDimensionIds(model, p1) == listOf({"k16"}));
  // A point nothing refers to.
  CHECK(relatedAnnotations(model, QStringLiteral("p9")).isEmpty());
  // Not a point or curve of the sketch: a constraint's id, an unknown id,
  // nothing.
  CHECK(relatedAnnotations(model, QStringLiteral("k12")).isEmpty());
  CHECK(relatedAnnotations(model, QStringLiteral("c99")).isEmpty());
  CHECK(relatedAnnotations(model, QString()).isEmpty());
}

void toggle() {
  // Both shown: both hidden. Either or both hidden: both shown.
  const AnnotationDisplay both = toggledAnnotations({true, true});
  CHECK(!both.dimensions && !both.constraints);
  const AnnotationDisplay noConstraints = toggledAnnotations({true, false});
  CHECK(noConstraints.dimensions && noConstraints.constraints);
  const AnnotationDisplay noDimensions = toggledAnnotations({false, true});
  CHECK(noDimensions.dimensions && noDimensions.constraints);
  const AnnotationDisplay none = toggledAnnotations({false, false});
  CHECK(none.dimensions && none.constraints);
  // Twice from both shown: back as it was.
  const AnnotationDisplay again = toggledAnnotations(both);
  CHECK(again.dimensions && again.constraints);
  // The rest's timing: a short rest, and a linger long enough to reach a
  // symbol beside the curve.
  CHECK(kRevealDelayMs == 500);
  CHECK(kRevealLingerMs > 0);
}

void stepTargets() {
  const SketchModel model = sketch();
  // A Tangent-like step of one constraint: its cell and its hover list.
  CHECK(stepRevealTarget(model, QString(), listOf({"k12"}), true) == QStringLiteral("k12"));
  // Not while the pointer is on neither.
  CHECK(stepRevealTarget(model, QString(), listOf({"k12"}), false).isEmpty());
  // A step of several items: nothing as a whole, its constraint's row only.
  const QStringList line = listOf({"p1", "p2", "c3", "k11"});
  CHECK(stepRevealTarget(model, QString(), line, true).isEmpty());
  CHECK(stepRevealTarget(model, QStringLiteral("k11"), line, true) == QStringLiteral("k11"));
  // A row of a curve, a point or a dimension reveals no constraint, and
  // does not fall back to the step's.
  CHECK(stepRevealTarget(model, QStringLiteral("c3"), line, true).isEmpty());
  CHECK(stepRevealTarget(model, QStringLiteral("p1"), listOf({"p1"}), true).isEmpty());
  CHECK(stepRevealTarget(model, QStringLiteral("k15"), listOf({"k15"}), true).isEmpty());
  // A step of one dimension or one point: no constraint.
  CHECK(stepRevealTarget(model, QString(), listOf({"k15"}), true).isEmpty());
  CHECK(stepRevealTarget(model, QString(), listOf({"p9"}), true).isEmpty());
  // An id the sketch lacks.
  CHECK(stepRevealTarget(model, QString(), listOf({"k99"}), true).isEmpty());
  CHECK(stepRevealTarget(model, QStringLiteral("k99"), line, true).isEmpty());
}

void stepSources() {
  StepReveal reveal;
  CHECK(reveal.empty());
  CHECK(reveal.describe() == QStringLiteral("none"));
  CHECK(!reveal.shows(QString()));
  // The hover alone.
  reveal.hovered = QStringLiteral("k12");
  CHECK(reveal.shows(QStringLiteral("k12")));
  CHECK(!reveal.shows(QStringLiteral("k11")));
  CHECK(reveal.describe() == QStringLiteral("k12 (hover)"));
  // Another constraint selected meanwhile (not revealed): not kept.
  CHECK(!reveal.followSelection(listOf({"k11"})));
  CHECK(!reveal.shows(QStringLiteral("k11")));
  // Clicked while revealed: kept by the selection too.
  CHECK(reveal.followSelection(listOf({"k11", "k12"})));
  CHECK(reveal.describe() == QStringLiteral("k12 (hover, selection)"));
  CHECK(!reveal.followSelection(listOf({"k11", "k12"})));
  // The hover ends: the selection keeps it.
  reveal.hovered.clear();
  CHECK(reveal.shows(QStringLiteral("k12")));
  CHECK(reveal.describe() == QStringLiteral("k12 (selection)"));
  // Another step hovered: both, the hovered one first.
  reveal.hovered = QStringLiteral("k13");
  CHECK(reveal.describe() == QStringLiteral("k13 (hover), k12 (selection)"));
  // Deselected: the hover still shows its own, the deselected goes.
  CHECK(reveal.followSelection(QStringList()));
  CHECK(!reveal.shows(QStringLiteral("k12")));
  CHECK(reveal.shows(QStringLiteral("k13")));
  CHECK(reveal.describe() == QStringLiteral("k13 (hover)"));
  // Selected again and then deleted: the sketch without it ends both.
  CHECK(reveal.followSelection(listOf({"k13"})));
  CHECK(!reveal.keepOnly(ids({"k11", "k12", "k13"})));
  CHECK(reveal.keepOnly(ids({"k11", "k12"})));
  CHECK(reveal.empty());
  CHECK(reveal.describe() == QStringLiteral("none"));
  // Undone: nothing comes back by itself.
  CHECK(!reveal.keepOnly(ids({"k11", "k12", "k13"})));
  CHECK(!reveal.shows(QStringLiteral("k13")));
}

} // namespace

int sketchHoverRevealTests() {
  failures = 0;
  curves();
  points();
  toggle();
  stepTargets();
  stepSources();
  return failures;
}

MITCAD_UNIT_TEST(sketchHoverRevealTests);
