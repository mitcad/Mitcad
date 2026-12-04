// SPDX-License-Identifier: MIT
// The Sketch Palette's filter of constraint symbols and projected geometry
// (mitcad#3239, GitHub mitcad/Mitcad#1104): the list of a sketch's symbol
// types A to Z by their names, Fix among them; choices applied, cleared
// with the last ones kept for the next apply; an empty choice that hides
// every listed type; Projected geometry apart from the types; and which
// points and curves are projected geometry.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"
#include "sketch/SymbolFilter.hpp"

#include <cstdio>

#include <QHash>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "symbol_filter.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// The names the palette shows (constraintName, and Fix for a fixed
// entity's symbol).
QHash<QString, QString> names() {
  return {{QStringLiteral("coincident"), QStringLiteral("Coincident")},
          {QStringLiteral("equal"), QStringLiteral("Equal")},
          {QStringLiteral("fix"), QStringLiteral("Fix")},
          {QStringLiteral("horizontal"), QStringLiteral("Horizontal")},
          {QStringLiteral("parallel"), QStringLiteral("Parallel")},
          {QStringLiteral("perpendicular"), QStringLiteral("Perpendicular")},
          {QStringLiteral("symmetric"), QStringLiteral("Symmetry")},
          {QStringLiteral("smooth"), QStringLiteral("Curvature")}};
}

// The types as the overlay lists them: in the symbols' layout order, a
// type once.
QStringList listed() {
  return {QStringLiteral("horizontal"), QStringLiteral("parallel"), QStringLiteral("equal"),
          QStringLiteral("perpendicular"), QStringLiteral("coincident"), QStringLiteral("fix")};
}

void sorting() {
  // A to Z by the displayed names, Fix among them, each once.
  const QStringList sorted = sortedSymbolTypes(
      listed() + QStringList{QStringLiteral("parallel"), QStringLiteral("smooth"), QStringLiteral("symmetric")},
      names());
  CHECK(sorted == (QStringList{QStringLiteral("coincident"), QStringLiteral("smooth"), QStringLiteral("equal"),
                               QStringLiteral("fix"), QStringLiteral("horizontal"), QStringLiteral("parallel"),
                               QStringLiteral("perpendicular"), QStringLiteral("symmetric")}));
  // A type without a name sorts by itself; nothing listed, nothing shown.
  CHECK(sortedSymbolTypes({QStringLiteral("zeta"), QStringLiteral("equal")}, names()) ==
        (QStringList{QStringLiteral("equal"), QStringLiteral("zeta")}));
  CHECK(sortedSymbolTypes({}, names()).isEmpty());
  // Types the palette names alike are one.
  CHECK(symbolFilterType(QStringLiteral("horizontal_points")) == QStringLiteral("horizontal"));
  CHECK(symbolFilterType(QStringLiteral("vertical_points")) == QStringLiteral("vertical"));
  CHECK(symbolFilterType(QStringLiteral("fix")) == QStringLiteral("fix"));
}

void choices() {
  SymbolFilter filter;
  // The sketch starts with its usual visibility: everything drawn, and
  // everything chosen when the list first opens.
  CHECK(!filter.active());
  for (const QString& type : listed()) {
    CHECK(filter.shows(type));
    CHECK(filter.chosen(type));
  }
  CHECK(filter.showsProjected());
  CHECK(filter.projectedChosen());

  // A subset: Fix and Parallel drawn, the other listed types not; the
  // projected geometry hidden apart from the types.
  filter.apply(listed(), {QStringLiteral("fix"), QStringLiteral("parallel")}, false);
  CHECK(filter.active());
  CHECK(filter.shows(QStringLiteral("fix")));
  CHECK(filter.shows(QStringLiteral("parallel")));
  CHECK(!filter.shows(QStringLiteral("horizontal")));
  CHECK(!filter.shows(QStringLiteral("horizontal_points"))); // named alike
  CHECK(!filter.shows(QStringLiteral("equal")));
  CHECK(!filter.shows(QStringLiteral("coincident")));
  CHECK(!filter.shows(QStringLiteral("perpendicular")));
  // A type the sketch gets later is drawn.
  CHECK(filter.shows(QStringLiteral("tangent")));
  CHECK(!filter.showsProjected());
  CHECK(filter.hiddenTypes() == (QStringList{QStringLiteral("coincident"), QStringLiteral("equal"),
                                             QStringLiteral("horizontal"), QStringLiteral("perpendicular")}));

  // Cleared: everything drawn again, the last choices kept for the list.
  filter.clear();
  CHECK(!filter.active());
  for (const QString& type : listed()) {
    CHECK(filter.shows(type));
  }
  CHECK(filter.showsProjected());
  CHECK(filter.chosen(QStringLiteral("fix")));
  CHECK(filter.chosen(QStringLiteral("parallel")));
  CHECK(!filter.chosen(QStringLiteral("equal")));
  CHECK(!filter.projectedChosen());

  // Applied again with the same choices: as before.
  filter.apply(listed(), {QStringLiteral("fix"), QStringLiteral("parallel")}, false);
  CHECK(filter.active());
  CHECK(!filter.shows(QStringLiteral("equal")));
  CHECK(!filter.showsProjected());

  // None chosen: no listed type drawn; the projected geometry drawn.
  filter.apply(listed(), {}, true);
  for (const QString& type : listed()) {
    CHECK(!filter.shows(type));
    CHECK(!filter.chosen(type));
  }
  CHECK(filter.showsProjected());

  // Every type chosen and the projected geometry hidden: the types are
  // drawn, the projected geometry is not.
  filter.apply(listed(), listed(), false);
  for (const QString& type : listed()) {
    CHECK(filter.shows(type));
  }
  CHECK(filter.active());
  CHECK(!filter.showsProjected());
  CHECK(filter.hiddenTypes().isEmpty());
}

PointData point(const char* id, bool reference) {
  PointData p;
  p.id = QString::fromLatin1(id);
  p.reference = reference;
  p.fixed = reference;
  return p;
}

CurveData line(const char* id, bool reference) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.reference = reference;
  c.fixed = reference;
  return c;
}

void projected() {
  // c1 with its ends p2 and p3 projected (reference); c5 and p6 listed by
  // a projection without the reference flag; c4 and p7 ordinary.
  SketchModel model;
  model.points = {point("p2", true), point("p3", true), point("p6", false), point("p7", false)};
  model.curves = {line("c1", true), line("c4", false), line("c5", false)};
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F2:import(5)|F2:import(7)}");
  unflagged.entities = {QStringLiteral("p6"), QStringLiteral("c5")};
  model.projections.push_back(unflagged);
  CHECK(projectedEntity(model, QStringLiteral("c1")));
  CHECK(projectedEntity(model, QStringLiteral("p2")));
  CHECK(projectedEntity(model, QStringLiteral("p3")));
  CHECK(projectedEntity(model, QStringLiteral("c5")));
  CHECK(projectedEntity(model, QStringLiteral("p6")));
  CHECK(!projectedEntity(model, QStringLiteral("c4")));
  CHECK(!projectedEntity(model, QStringLiteral("p7")));
  CHECK(!projectedEntity(model, QStringLiteral("c99")));
  CHECK(!projectedEntity(model, QString()));
}

} // namespace

int symbolFilterTests() {
  failures = 0;
  sorting();
  choices();
  projected();
  return failures;
}

MITCAD_UNIT_TEST(symbolFilterTests);
