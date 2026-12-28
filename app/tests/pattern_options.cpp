// SPDX-License-Identifier: MIT
// The patterns' Direction Type and Distance Type (mitcad#545): the panels'
// choices as the definitions' `symmetric` and `distance_type` and back, Flip
// while symmetric; the Pattern Type a selection made before the command picks
// (mitcad#1290); the Operation of Mirror and the patterns as `combine` and
// back (mitcad#2617); the copies' cell names a new pattern asks for
// (mitcad#2815); Rectangular Pattern's Layout (mitcad#3209); components
// (mitcad#3111).
#include "UnitTests.hpp"
#include "commands/PatternOptions.hpp"
#include "framework/Command.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pattern_options.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::cmd;

void directionTypeTests() {
  // A direction without `symmetric` (the default, and older designs) is one
  // direction; an imported symmetric one shows Symmetric.
  CHECK(directionTypeOf(QJsonObject{}) == oneDirection());
  CHECK(directionTypeOf(QJsonObject{{QStringLiteral("symmetric"), false}}) == oneDirection());
  CHECK(directionTypeOf(QJsonObject{{QStringLiteral("symmetric"), true}}) == symmetricDirection());

  // Symmetric writes `symmetric: true`; One Direction leaves it out, also
  // where an edited definition had it.
  QJsonObject direction{{QStringLiteral("axis"), QStringLiteral("x")}, {QStringLiteral("quantity"), 3}};
  setDirectionType(direction, symmetricDirection());
  CHECK(direction.value(QStringLiteral("symmetric")).toBool());
  CHECK(directionTypeOf(direction) == symmetricDirection());
  setDirectionType(direction, oneDirection());
  CHECK(!direction.contains(QStringLiteral("symmetric")));
  CHECK(direction.size() == 2);

  // Flip negates only a direction of one way.
  CHECK(flipApplies(oneDirection(), true));
  CHECK(!flipApplies(oneDirection(), false));
  CHECK(!flipApplies(symmetricDirection(), true));
  CHECK(!flipApplies(symmetricDirection(), false));
}

// The Pattern Type a preselection picks (mitcad#1290), on the state the
// preselection leaves: the inputs' defaults (Pattern Type Bodies) and each
// item in the first input that took it.
void preselectedTypeTests() {
  const QString type = QStringLiteral("object_type");
  const auto started = [&type] {
    mitcad::CommandState state;
    state.setChoice(type, QStringLiteral("bodies"));
    return state;
  };
  // A hole's face: the Features input took it as its feature.
  const mitcad::SelectionItem hole{mitcad::SelectKind::Feature, QStringLiteral("F4"), QString(), QString()};
  mitcad::CommandState face = started();
  face.setItems(QStringLiteral("features"), {hole});
  choosePreselectedPatternType(face);
  CHECK(face.choice(type) == QStringLiteral("features"));
  CHECK(face.items(QStringLiteral("features")).size() == 1);

  // A body: Bodies stays.
  const mitcad::SelectionItem body{mitcad::SelectKind::Body, QStringLiteral("F2.b0"), QString(), QString()};
  mitcad::CommandState bodies = started();
  bodies.setItems(QStringLiteral("bodies"), {body});
  choosePreselectedPatternType(bodies);
  CHECK(bodies.choice(type) == QStringLiteral("bodies"));

  // A body and a feature: the body decides, Bodies stays.
  mitcad::CommandState both = started();
  both.setItems(QStringLiteral("bodies"), {body});
  both.setItems(QStringLiteral("features"), {hole});
  choosePreselectedPatternType(both);
  CHECK(both.choice(type) == QStringLiteral("bodies"));

  // Nothing taken, or only faces of no feature: Bodies stays, never Faces.
  mitcad::CommandState nothing = started();
  choosePreselectedPatternType(nothing);
  CHECK(nothing.choice(type) == QStringLiteral("bodies"));
  mitcad::CommandState faces = started();
  const mitcad::SelectionItem plain{mitcad::SelectKind::Face, QStringLiteral("B1"), QStringLiteral("f3"),
                                    QStringLiteral("plane")};
  faces.setItems(QStringLiteral("faces"), {plain});
  choosePreselectedPatternType(faces);
  CHECK(faces.choice(type) == QStringLiteral("bodies"));

  // An occurrence picked in the browser (mitcad#3111): Components.
  const mitcad::SelectionItem occurrence{mitcad::SelectKind::Component, QString(), QString(), QString(),
                                         QStringLiteral("O2")};
  mitcad::CommandState components = started();
  components.setItems(QStringLiteral("components"), {occurrence});
  choosePreselectedPatternType(components);
  CHECK(components.choice(type) == QStringLiteral("components"));
}

// The Operation of Mirror and Circular Pattern (mitcad#2617): Join of
// bodies writes `combine: true`, New Body and other Pattern Types leave it
// out; a definition with `combine` loads as Join.
void operationTests() {
  const QString bodies = QStringLiteral("bodies");
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("circular_pattern")}};
  setPatternOperation(def, bodies, joinOperation());
  CHECK(def.value(QStringLiteral("combine")).toBool());
  CHECK(patternOperationOf(def) == joinOperation());

  // New Body takes the flag out again, also where an edited definition had
  // it.
  setPatternOperation(def, bodies, newBodyOperation());
  CHECK(!def.contains(QStringLiteral("combine")));
  CHECK(def.size() == 1);
  CHECK(patternOperationOf(def) == newBodyOperation());

  // Join applies to bodies only: a pattern of features, faces or components
  // with the hidden choice left at Join has no `combine`.
  setPatternOperation(def, QStringLiteral("features"), joinOperation());
  CHECK(!def.contains(QStringLiteral("combine")));
  def.insert(QStringLiteral("combine"), true);
  setPatternOperation(def, QStringLiteral("faces"), joinOperation());
  CHECK(!def.contains(QStringLiteral("combine")));
  def.insert(QStringLiteral("combine"), true);
  setPatternOperation(def, QStringLiteral("components"), joinOperation());
  CHECK(!def.contains(QStringLiteral("combine")));

  // Older designs and imports: a definition already carrying the flag
  // shows Join; one without it, or with it false, New Body.
  CHECK(patternOperationOf(QJsonObject{{QStringLiteral("combine"), true}}) == joinOperation());
  CHECK(patternOperationOf(QJsonObject{{QStringLiteral("combine"), false}}) == newBodyOperation());
  CHECK(patternOperationOf(QJsonObject{}) == newBodyOperation());
  CHECK(joinOperation() == QStringLiteral("join"));
  CHECK(newBodyOperation() == QStringLiteral("new_body"));
}

// Copies named by their cells (mitcad#2815): a new pattern of features or
// faces asks for `cell_names`, one of bodies does not; an edited pattern
// keeps what it was loaded with.
void cellNamesTests() {
  const QString cellNames = QStringLiteral("cell_names");
  const QString features = QStringLiteral("features");
  // A new pattern: the panel's state has loaded nothing.
  mitcad::CommandState fresh;
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}};
  setCellNames(def, features, fresh);
  CHECK(def.value(cellNames).toBool());
  QJsonObject faces{{QStringLiteral("type"), QStringLiteral("circular_pattern")}};
  setCellNames(faces, QStringLiteral("faces"), fresh);
  CHECK(faces.value(cellNames).toBool());
  QJsonObject bodies{{QStringLiteral("type"), QStringLiteral("path_pattern")}, {cellNames, true}};
  setCellNames(bodies, QStringLiteral("bodies"), fresh);
  CHECK(!bodies.contains(cellNames));
  // Copies of components are occurrences keyed by their steps
  // (mitcad#3111): no cell names.
  QJsonObject components{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}};
  setCellNames(components, QStringLiteral("components"), fresh);
  CHECK(!components.contains(cellNames));

  // An edited pattern saved with cell names keeps them.
  mitcad::CommandState named;
  loadCellNames(QJsonObject{{cellNames, true}}, named);
  QJsonObject edited{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}};
  setCellNames(edited, features, named);
  CHECK(edited.value(cellNames).toBool());

  // One saved without them (a design made before, an import) keeps its
  // element numbers' names: the definition has no `cell_names`.
  mitcad::CommandState older;
  loadCellNames(QJsonObject{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}}, older);
  QJsonObject kept{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}};
  setCellNames(kept, features, older);
  CHECK(!kept.contains(cellNames));
  CHECK(kept.size() == 1);
}

// Rectangular Pattern's Layout (mitcad#3209): Two Sides writes `layout:
// "two_sided"` and its directions go one way each; Grid leaves the key out,
// as every pattern made before reads; the options in words end with "two
// sides".
void layoutTests() {
  const QString layout = QStringLiteral("layout");
  // A definition without `layout` (the default, older designs) is a grid.
  CHECK(layoutOf(QJsonObject{}) == gridLayout());
  CHECK(layoutOf(QJsonObject{{layout, QStringLiteral("grid")}}) == gridLayout());
  CHECK(layoutOf(QJsonObject{{layout, QStringLiteral("two_sided")}}) == twoSidedLayout());

  QJsonObject def{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")}};
  setLayout(def, twoSidedLayout());
  CHECK(def.value(layout).toString() == QStringLiteral("two_sided"));
  CHECK(layoutOf(def) == twoSidedLayout());
  setLayout(def, gridLayout());
  CHECK(!def.contains(layout));
  CHECK(def.size() == 1);

  // Two Sides builds each direction one way, whatever Direction Type was
  // chosen before; a grid keeps the choice.
  CHECK(directionTypeIn(twoSidedLayout(), symmetricDirection()) == oneDirection());
  CHECK(directionTypeIn(twoSidedLayout(), oneDirection()) == oneDirection());
  CHECK(directionTypeIn(gridLayout(), symmetricDirection()) == symmetricDirection());
  CHECK(directionTypeIn(gridLayout(), oneDirection()) == oneDirection());

  // The reported pattern: 3 at 25 mm along Y, 3 at 30 mm against it.
  const QJsonObject twoSided{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")},
                             {QStringLiteral("direction1"),
                              QJsonObject{{QStringLiteral("axis"), QStringLiteral("y")},
                                          {QStringLiteral("quantity"), 3},
                                          {QStringLiteral("distance"), QStringLiteral("25 mm")}}},
                             {QStringLiteral("direction2"),
                              QJsonObject{{QStringLiteral("axis"), QStringLiteral("y")},
                                          {QStringLiteral("quantity"), 3},
                                          {QStringLiteral("distance"), QStringLiteral("-30 mm")}}},
                             {layout, QStringLiteral("two_sided")}};
  CHECK(patternOptionsText(twoSided) == QStringLiteral("direction 1 one direction, quantity 3, spacing 25 mm; "
                                                       "direction 2 one direction, quantity 3, spacing -30 mm; "
                                                       "two sides"));
}

// Distance Type To Object (mitcad#3316): the directions measured to an
// object read "to object", with their offsets.
void toObjectTests() {
  CHECK(toObjectDistance() == QStringLiteral("to_object"));
  const QJsonObject face{{QStringLiteral("body"), QStringLiteral("F1.b0")},
                         {QStringLiteral("face"), QStringLiteral("F1:end")}};
  const QJsonObject toObject{{QStringLiteral("type"), QStringLiteral("rectangular_pattern")},
                             {QStringLiteral("distance_type"), QStringLiteral("to_object")},
                             {QStringLiteral("direction1"),
                              QJsonObject{{QStringLiteral("axis"), QStringLiteral("x")},
                                          {QStringLiteral("quantity"), 5},
                                          {QStringLiteral("from"), face},
                                          {QStringLiteral("to"), face}}},
                             {QStringLiteral("direction2"),
                              QJsonObject{{QStringLiteral("axis"), QStringLiteral("y")},
                                          {QStringLiteral("quantity"), 3},
                                          {QStringLiteral("symmetric"), true},
                                          {QStringLiteral("from"), face},
                                          {QStringLiteral("to"), face},
                                          {QStringLiteral("offset"), QStringLiteral("5 mm")}}}};
  CHECK(patternOptionsText(toObject) == QStringLiteral("direction 1 one direction, quantity 5, to object; "
                                                       "direction 2 symmetric, quantity 3, to object, offset 5 mm"));
}

// Pattern increments, boundary and copies placed by hand (mitcad#5440).
void incrementTests() {
  // The fields' defaults leave the keys out; any other value or any
  // expression naming a parameter is written, as typed.
  CHECK(isDefaultStep(QStringLiteral("0 mm"), 0.0, 0.0));
  CHECK(isDefaultStep(QStringLiteral("0"), 0.0, 0.0));
  CHECK(isDefaultStep(QStringLiteral("100"), 100.0, 100.0));
  CHECK(isDefaultStep(QString(), std::nan(""), 100.0));
  CHECK(!isDefaultStep(QStringLiteral("-2.5 mm"), -2.5, 0.0));
  CHECK(!isDefaultStep(QStringLiteral("0.03 in"), 0.762, 0.0));
  CHECK(!isDefaultStep(QStringLiteral("90"), 90.0, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("120"), 120.0, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("0"), 0.0, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("-10"), -10.0, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("87.3"), 87.3, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("shrink"), 100.0, 100.0));
  CHECK(!isDefaultStep(QStringLiteral("d5 - d5"), 0.0, 0.0));
  CHECK(!isDefaultStep(QStringLiteral("oops"), std::nan(""), 0.0));

  // Cells of a grid of 4 × 3, element = i + 4 j; symmetric positions 0, 1,
  // -1 (three) and 0, 1, -1, -2 (four).
  const QVector<int> grid{4, 3};
  CHECK(elementCell(0, grid, {false, false}, false).isEmpty());
  CHECK(cellText(elementCell(2, grid, {false, false}, false)) == QStringLiteral("2"));
  CHECK(cellText(elementCell(5, grid, {false, false}, false)) == QStringLiteral("1, 1"));
  CHECK(cellText(elementCell(8, grid, {false, false}, false)) == QStringLiteral("0, 2"));
  CHECK(elementCell(12, grid, {false, false}, false).isEmpty());
  CHECK(cellText(elementCell(3, grid, {true, false}, false)) == QStringLiteral("-2"));
  CHECK(cellText(elementCell(10, grid, {false, true}, false)) == QStringLiteral("2, -1"));
  // Two Sides: direction 1's run, then direction 2's after the original.
  CHECK(cellText(elementCell(3, grid, {false, false}, true)) == QStringLiteral("3"));
  CHECK(cellText(elementCell(4, grid, {false, false}, true)) == QStringLiteral("0, 1"));
  CHECK(cellText(elementCell(5, grid, {false, false}, true)) == QStringLiteral("0, 2"));
  CHECK(elementCell(6, grid, {false, false}, true).isEmpty());
  // Typed back: trailing zeros left out, not a number gives none.
  CHECK(cellText(cellOf(QStringLiteral(" 2 , 1 "))) == QStringLiteral("2, 1"));
  CHECK(cellText(cellOf(QStringLiteral("3, 0, 0"))) == QStringLiteral("3"));
  CHECK(cellOf(QStringLiteral("two")).isEmpty());
  CHECK(cellOf(QString()).isEmpty());

  // A dot's click turns a copy off and on again.
  CHECK(toggledNumbers(QStringLiteral("5, 2"), 3) == QStringLiteral("2, 3, 5"));
  CHECK(toggledNumbers(QStringLiteral("2, 3, 5"), 3) == QStringLiteral("2, 5"));

  // The log's words: the steps, the boundary and the copies placed by hand
  // added to what they said; a pattern without them reads as before.
  const QJsonObject stepped{
      {QStringLiteral("type"), QStringLiteral("rectangular_pattern")},
      {QStringLiteral("direction1"),
       QJsonObject{{QStringLiteral("axis"), QStringLiteral("x")},
                   {QStringLiteral("quantity"), 4},
                   {QStringLiteral("distance"), QStringLiteral("50 mm")},
                   {QStringLiteral("distance_step"), QStringLiteral("-2.5 mm")},
                   {QStringLiteral("size_step"), QStringLiteral("90")},
                   {QStringLiteral("param_steps"),
                    QJsonArray{QJsonObject{{QStringLiteral("parameter"), QStringLiteral("d33")},
                                           {QStringLiteral("step"), QStringLiteral("-3")}}}}}},
      {QStringLiteral("boundary"), QJsonObject{{QStringLiteral("type"), QStringLiteral("face")}}},
      {QStringLiteral("overrides"), QJsonArray{QJsonObject{{QStringLiteral("cell"), QJsonArray{2}}}}}};
  CHECK(patternOptionsText(stepped) ==
        QStringLiteral("direction 1 one direction, quantity 4, spacing 50 mm, distance step -2.5 mm, size per step "
                       "90 %, 1 parameter step; inside a boundary; 1 copy placed by hand"));
  const QJsonObject turned{{QStringLiteral("type"), QStringLiteral("circular_pattern")},
                           {QStringLiteral("quantity"), 6},
                           {QStringLiteral("angle"), QStringLiteral("360 deg")},
                           {QStringLiteral("angle_step"), QStringLiteral("5 deg")}};
  CHECK(patternOptionsText(turned) ==
        QStringLiteral("one direction, quantity 6, angle 360 deg, angle step 5 deg"));

  // A Spacing or Total Angle of 0 with a Parameter Step (mitcad#5891): the
  // steps alone place the copies; the value is written and read as typed.
  const QJsonObject placedBySteps{
      {QStringLiteral("type"), QStringLiteral("rectangular_pattern")},
      {QStringLiteral("direction1"),
       QJsonObject{{QStringLiteral("axis"), QStringLiteral("x")},
                   {QStringLiteral("quantity"), 7},
                   {QStringLiteral("distance"), QStringLiteral("0 mm")},
                   {QStringLiteral("param_steps"),
                    QJsonArray{QJsonObject{{QStringLiteral("parameter"), QStringLiteral("d4")},
                                           {QStringLiteral("step"), QStringLiteral("10")}}}}}}};
  CHECK(patternOptionsText(placedBySteps) ==
        QStringLiteral("direction 1 one direction, quantity 7, spacing 0 mm, 1 parameter step"));
  const QJsonObject turnedBySteps{
      {QStringLiteral("type"), QStringLiteral("circular_pattern")},
      {QStringLiteral("quantity"), 5},
      {QStringLiteral("angle"), QStringLiteral("0 deg")},
      {QStringLiteral("param_steps"),
       QJsonArray{QJsonObject{{QStringLiteral("parameter"), QStringLiteral("d7")},
                              {QStringLiteral("step"), QStringLiteral("15 deg")}}}}};
  CHECK(patternOptionsText(turnedBySteps) ==
        QStringLiteral("one direction, quantity 5, angle 0 deg, 1 parameter step"));
}

} // namespace

int patternOptionsTests() {
  failures = 0;
  directionTypeTests();
  preselectedTypeTests();
  operationTests();
  cellNamesTests();
  layoutTests();
  toObjectTests();
  incrementTests();
  return failures;
}
MITCAD_UNIT_TEST(patternOptionsTests);
