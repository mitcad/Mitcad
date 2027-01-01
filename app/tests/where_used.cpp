// SPDX-License-Identifier: MIT
// Where Used… of a parameter (mitcad#3112, GitHub mitcad/Mitcad#955): each
// use in words without ids, the parameters a field's value lets it choose
// from, and the read-only window on a source of the test's own: the choice
// between a value's parameters, an unused parameter's empty result, a
// design that is computing, and nothing asked of the design but queries.
// mitcad#3308: Extrude's second side apart from the first, a use inside a
// component named with it, and every word through the catalogue.
#include "UnitTests.hpp"

#include <cstdio>

#include <QComboBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QTranslator>
#include <QTreeWidget>

#include "framework/ModelBusy.hpp"
#include "framework/WhereUsedDialog.hpp"

namespace {

int failures = 0;

void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "where_used.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

QJsonObject use(const char* kind, QJsonObject fields, const QStringList& via = {}) {
  fields.insert(QStringLiteral("kind"), QLatin1String(kind));
  fields.insert(QStringLiteral("via"), QJsonArray::fromStringList(via));
  fields.insert(QStringLiteral("direct"), via.isEmpty());
  return fields;
}

// The uses of `width` as the model gives them for the ticket's design: the
// width dimension of Sketch1 directly, Extrude1's distance through `depth`,
// `depth`'s formula and the suppression of Extrude1.
QJsonArray widthUses() {
  return {
      use("dimension", {{QStringLiteral("owner"), QStringLiteral("Sketch1")},
                        {QStringLiteral("owner_type"), QStringLiteral("sketch")},
                        {QStringLiteral("field"), QStringLiteral("length")},
                        {QStringLiteral("slot"), QStringLiteral("dimensions[k1].length")},
                        {QStringLiteral("parameter"), QStringLiteral("d1")},
                        {QStringLiteral("own"), true},
                        {QStringLiteral("expression"), QStringLiteral("width")}}),
      use("field", {{QStringLiteral("owner"), QStringLiteral("Extrude1")},
                    {QStringLiteral("owner_type"), QStringLiteral("extrude")},
                    {QStringLiteral("field"), QStringLiteral("distance")},
                    {QStringLiteral("slot"), QStringLiteral("extent.distance")},
                    {QStringLiteral("parameter"), QStringLiteral("d3")},
                    {QStringLiteral("own"), true},
                    {QStringLiteral("expression"), QStringLiteral("depth")}},
          {QStringLiteral("depth")}),
      use("formula", {{QStringLiteral("parameter"), QStringLiteral("depth")},
                      {QStringLiteral("expression"), QStringLiteral("width / 2")}}),
      use("other", {{QStringLiteral("text"), QStringLiteral("the suppression of Extrude1")}}),
  };
}

void rowTests() {
  using mitcad::whereUsedRow;
  const QJsonArray uses = widthUses();
  const mitcad::WhereUsedRow dimension = whereUsedRow(uses[0].toObject());
  CHECK(dimension.owner == QStringLiteral("Sketch1"));
  CHECK(dimension.use == QStringLiteral("Length dimension d1"));
  CHECK(dimension.value == QStringLiteral("width"));
  CHECK(dimension.reached == QStringLiteral("Directly"));
  const mitcad::WhereUsedRow field = whereUsedRow(uses[1].toObject());
  CHECK(field.owner == QStringLiteral("Extrude1"));
  CHECK(field.use == QStringLiteral("Distance (d3)"));
  CHECK(field.value == QStringLiteral("depth"));
  CHECK(field.reached == QStringLiteral("Through depth"));
  const mitcad::WhereUsedRow formula = whereUsedRow(uses[2].toObject());
  CHECK(formula.owner == QStringLiteral("User Parameters"));
  CHECK(formula.use == QStringLiteral("Formula of depth"));
  CHECK(formula.value == QStringLiteral("width / 2"));
  const mitcad::WhereUsedRow other = whereUsedRow(uses[3].toObject());
  CHECK(other.owner.isEmpty());
  CHECK(other.use == QStringLiteral("The suppression of Extrude1"));
  CHECK(other.value.isEmpty());
  // A dimension that holds the parameter itself, a suppressed feature's
  // field held directly, and a chain of two formulas.
  const mitcad::WhereUsedRow held =
      whereUsedRow(use("dimension", {{QStringLiteral("owner"), QStringLiteral("Sketch2")},
                                     {QStringLiteral("field"), QStringLiteral("horizontal distance")},
                                     {QStringLiteral("slot"), QStringLiteral("dimensions[k7].horizontal_distance")},
                                     {QStringLiteral("parameter"), QStringLiteral("width")},
                                     {QStringLiteral("expression"), QStringLiteral("width")}}));
  CHECK(held.use == QStringLiteral("Horizontal distance dimension"));
  const mitcad::WhereUsedRow suppressed =
      whereUsedRow(use("field", {{QStringLiteral("owner"), QStringLiteral("Fillet1")},
                                 {QStringLiteral("owner_type"), QStringLiteral("fillet")},
                                 {QStringLiteral("suppressed"), true},
                                 {QStringLiteral("field"), QStringLiteral("radius")},
                                 {QStringLiteral("slot"), QStringLiteral("radius")},
                                 {QStringLiteral("parameter"), QStringLiteral("r")},
                                 {QStringLiteral("expression"), QStringLiteral("r")}},
                       {QStringLiteral("depth"), QStringLiteral("r")}));
  CHECK(suppressed.owner == QStringLiteral("Fillet1 (suppressed)"));
  CHECK(suppressed.use == QStringLiteral("Radius"));
  CHECK(suppressed.reached == QStringLiteral("Through depth, r"));
}

// mitcad#3308: an Extrude to two sides whose distances, tapers and wall
// thicknesses use one parameter, as the model gives them.
QJsonObject extrudeUse(const char* slot, const char* words, const char* parameter) {
  return use("field", {{QStringLiteral("owner"), QStringLiteral("Extrude2")},
                       {QStringLiteral("owner_type"), QStringLiteral("extrude")},
                       {QStringLiteral("field"), QLatin1String(words)},
                       {QStringLiteral("slot"), QLatin1String(slot)},
                       {QStringLiteral("parameter"), QLatin1String(parameter)},
                       {QStringLiteral("own"), true},
                       {QStringLiteral("expression"), QStringLiteral("width")}});
}

// The values of an airfoil's families, at a wing's ends and in a sketch
// (mitcad#6187).
void airfoilTests() {
  using mitcad::whereUsedRow;
  const auto named = [](const char* slot) {
    return whereUsedRow(use("field", {{QStringLiteral("owner"), QStringLiteral("Wing1")},
                                      {QStringLiteral("owner_type"), QStringLiteral("other")},
                                      {QStringLiteral("field"), QStringLiteral("a value")},
                                      {QStringLiteral("slot"), QLatin1String(slot)},
                                      {QStringLiteral("parameter"), QStringLiteral("width")},
                                      {QStringLiteral("expression"), QStringLiteral("width")}}))
        .use;
  };
  CHECK(named("root_profile.design_lift_coefficient") == QStringLiteral("Root Design Lift Coefficient"));
  CHECK(named("tip_profile.thickness_position_ratio") == QStringLiteral("Tip Thickness Position"));
  CHECK(named("airfoils[k1].profile.uniform_load_ratio") == QStringLiteral("Uniform Load"));
  CHECK(named("airfoils[k1].profile.thickness_ratio") == QStringLiteral("Thickness"));
  // A propeller's stations and tip (mitcad#7254).
  CHECK(named("stations[s4].chord") == QStringLiteral("Station Chord"));
  CHECK(named("stations[s4].profile.thickness_ratio") == QStringLiteral("Thickness"));
  CHECK(named("tip.length") == QStringLiteral("Tip Length"));
  // A fan's parts (mitcad#8138): not "Diameter" for each of them.
  CHECK(named("mount.diameter") == QStringLiteral("Mount Diameter"));
  CHECK(named("scroll.tongue_gap") == QStringLiteral("Tongue Gap"));
}

void secondSideTests() {
  using mitcad::whereUsedRow;
  // The two sides' distances: two uses told apart, by the panel's labels.
  const mitcad::WhereUsedRow first = whereUsedRow(extrudeUse("extent.side1.distance", "distance", "d4"));
  const mitcad::WhereUsedRow second = whereUsedRow(extrudeUse("extent.side2.distance", "distance of side 2", "d5"));
  CHECK(first.use == QStringLiteral("Distance (d4)"));
  CHECK(second.use == QStringLiteral("Distance 2 (d5)"));
  CHECK(whereUsedRow(extrudeUse("extent.side2.taper", "taper of side 2", "d6")).use ==
        QStringLiteral("Taper Angle 2 (d6)"));
  CHECK(whereUsedRow(extrudeUse("extent.side1.taper", "taper", "d7")).use == QStringLiteral("Taper Angle (d7)"));
  CHECK(whereUsedRow(extrudeUse("extent.side2.offset", "offset of side 2", "d8")).use ==
        QStringLiteral("Offset 2 (d8)"));
  CHECK(whereUsedRow(extrudeUse("start.offset", "offset", "d9")).use == QStringLiteral("Start Offset (d9)"));
  CHECK(whereUsedRow(extrudeUse("thin.thickness", "thickness", "d10")).use == QStringLiteral("Wall Thickness (d10)"));
  CHECK(whereUsedRow(extrudeUse("thin.side2.thickness", "thickness of side 2", "d11")).use ==
        QStringLiteral("Wall Thickness 2 (d11)"));
  // Another feature's second side, and a field by its name without ids.
  const QJsonObject other = use("field", {{QStringLiteral("owner"), QStringLiteral("Wall1")},
                                          {QStringLiteral("owner_type"), QStringLiteral("other")},
                                          {QStringLiteral("field"), QStringLiteral("thickness of side 2")},
                                          {QStringLiteral("slot"), QStringLiteral("walls.side2.thickness")},
                                          {QStringLiteral("parameter"), QStringLiteral("width")},
                                          {QStringLiteral("expression"), QStringLiteral("width")}});
  CHECK(whereUsedRow(other).use == QStringLiteral("Thickness of Side 2"));
  const QJsonObject pattern = use("field", {{QStringLiteral("owner"), QStringLiteral("Sketch3")},
                                            {QStringLiteral("owner_type"), QStringLiteral("sketch")},
                                            {QStringLiteral("field"), QStringLiteral("pattern spacing")},
                                            {QStringLiteral("slot"), QStringLiteral("patterns[k4].spacing")},
                                            {QStringLiteral("parameter"), QStringLiteral("width")},
                                            {QStringLiteral("expression"), QStringLiteral("width")}});
  CHECK(whereUsedRow(pattern).use == QStringLiteral("Pattern Spacing"));
  // A sketch airfoil's values as its panel names them (mitcad#6184), not
  // as another feature's of the same name.
  const auto airfoilUse = [](const char* slot, const char* field) {
    return use("field", {{QStringLiteral("owner"), QStringLiteral("Sketch4")},
                         {QStringLiteral("owner_type"), QStringLiteral("sketch")},
                         {QStringLiteral("field"), QLatin1String(field)},
                         {QStringLiteral("slot"), QStringLiteral("airfoils[k1].") + QLatin1String(slot)},
                         {QStringLiteral("parameter"), QStringLiteral("width")},
                         {QStringLiteral("expression"), QStringLiteral("width")}});
  };
  CHECK(whereUsedRow(airfoilUse("placement.chord", "chord")).use == QStringLiteral("Chord Length"));
  CHECK(whereUsedRow(airfoilUse("placement.x", "x")).use == QStringLiteral("Position X"));
  CHECK(whereUsedRow(airfoilUse("profile.camber_position_ratio", "camber position ratio")).use ==
        QStringLiteral("Camber Position"));
  CHECK(whereUsedRow(airfoilUse("trailing_edge.thickness", "thickness")).use == QStringLiteral("Edge Thickness"));
  // A name without a label keeps the model's words.
  const QJsonObject unknown = use("field", {{QStringLiteral("owner"), QStringLiteral("Thing1")},
                                            {QStringLiteral("owner_type"), QStringLiteral("other")},
                                            {QStringLiteral("field"), QStringLiteral("new value")},
                                            {QStringLiteral("slot"), QStringLiteral("new_value")},
                                            {QStringLiteral("parameter"), QStringLiteral("width")},
                                            {QStringLiteral("expression"), QStringLiteral("width")}});
  CHECK(whereUsedRow(unknown).use == QStringLiteral("New value"));
}

// mitcad#3308: a use inside a component other than the design's root
// names the component with its owner, suppressed or not; a formula's too.
void componentTests() {
  using mitcad::whereUsedRow;
  const QJsonObject inBracket = use("dimension", {{QStringLiteral("owner"), QStringLiteral("Sketch1")},
                                                  {QStringLiteral("owner_type"), QStringLiteral("sketch")},
                                                  {QStringLiteral("component"), QStringLiteral("Bracket")},
                                                  {QStringLiteral("field"), QStringLiteral("length")},
                                                  {QStringLiteral("slot"), QStringLiteral("dimensions[k1].length")},
                                                  {QStringLiteral("parameter"), QStringLiteral("d1")},
                                                  {QStringLiteral("own"), true},
                                                  {QStringLiteral("expression"), QStringLiteral("width")}});
  CHECK(whereUsedRow(inBracket).owner == QStringLiteral("Sketch1 in Bracket"));
  QJsonObject suppressed = inBracket;
  suppressed.insert(QStringLiteral("suppressed"), true);
  CHECK(whereUsedRow(suppressed).owner == QStringLiteral("Sketch1 in Bracket (suppressed)"));
  const QJsonObject formula = use("formula", {{QStringLiteral("owner"), QStringLiteral("Extrude3")},
                                              {QStringLiteral("component"), QStringLiteral("Bracket")},
                                              {QStringLiteral("parameter"), QStringLiteral("d12")},
                                              {QStringLiteral("expression"), QStringLiteral("width * 2")}});
  CHECK(whereUsedRow(formula).owner == QStringLiteral("Extrude3 in Bracket"));
}

// A language whose every text is its source in brackets: what stays
// English shows outside them.
class BracketTranslator : public QTranslator {
public:
  QString translate(const char* /*context*/, const char* source, const char* /*disambiguation*/,
                    int /*n*/) const override {
    return QStringLiteral("[%1]").arg(QString::fromUtf8(source));
  }
  bool isEmpty() const override { return false; }
};

// mitcad#3308: in another language the field words are the catalogue's,
// none inserted in English: each field, owner and template went through
// the translation.
void languageTests() {
  using mitcad::whereUsedRow;
  BracketTranslator language;
  QCoreApplication::installTranslator(&language);
  const mitcad::WhereUsedRow dimension = whereUsedRow(widthUses()[0].toObject());
  CHECK(dimension.use == QStringLiteral("[%1 dimension %2]").arg(QStringLiteral("[Length]"), QStringLiteral("d1")));
  const mitcad::WhereUsedRow distance = whereUsedRow(extrudeUse("extent.side2.distance", "distance of side 2", "d5"));
  CHECK(distance.use == QStringLiteral("[%1 (%2)]").arg(QStringLiteral("[Distance 2]"), QStringLiteral("d5")));
  const mitcad::WhereUsedRow wall = whereUsedRow(extrudeUse("thin.side2.thickness", "thickness of side 2", "d11"));
  CHECK(wall.use == QStringLiteral("[%1 (%2)]").arg(QStringLiteral("[Wall Thickness 2]"), QStringLiteral("d11")));
  const mitcad::WhereUsedRow bend =
      whereUsedRow(use("field", {{QStringLiteral("owner"), QStringLiteral("Flange1")},
                                 {QStringLiteral("owner_type"), QStringLiteral("flange")},
                                 {QStringLiteral("component"), QStringLiteral("Bracket")},
                                 {QStringLiteral("field"), QStringLiteral("bend radius")},
                                 {QStringLiteral("slot"), QStringLiteral("bend_radius")},
                                 {QStringLiteral("parameter"), QStringLiteral("width")},
                                 {QStringLiteral("expression"), QStringLiteral("width")}}));
  CHECK(bend.use == QStringLiteral("[Bend Radius]"));
  CHECK(bend.owner == QStringLiteral("[%1 in %2]").arg(QStringLiteral("Flange1"), QStringLiteral("Bracket")));
  // The model's English words show nowhere.
  for (const mitcad::WhereUsedRow& row : {dimension, distance, wall, bend}) {
    CHECK(!row.use.contains(QStringLiteral("side 2")) && !row.use.contains(QStringLiteral("bend radius")));
  }
  QCoreApplication::removeTranslator(&language);
}

struct Source {
  mitcad::ParameterSource source;
  int changes = 0;          // addParameter calls: none expected
  QJsonObject lastRequest;  // the last query asked
  int queries = 0;
};

void makeSource(Source& s) {
  s.source.parameters = [] { return QJsonArray(); };
  s.source.addParameter = [&s](const QJsonObject&, QString*) {
    ++s.changes;
    return true;
  };
  s.source.lengthUnit = [] { return QStringLiteral("mm"); };
  s.source.query = [&s](const QJsonObject& request) -> QJsonObject {
    ++s.queries;
    s.lastRequest = request;
    if (request.contains(QStringLiteral("expression"))) {
      QJsonArray names;
      if (request.value(QStringLiteral("expression")).toString().contains(QStringLiteral("width"))) {
        names << QStringLiteral("width");
      }
      if (request.value(QStringLiteral("expression")).toString().contains(QStringLiteral("gap"))) {
        names << QStringLiteral("gap");
      }
      if (request.contains(QStringLiteral("own"))) {
        names << request.value(QStringLiteral("own")).toString();
      }
      return {{QStringLiteral("parameters"), names}};
    }
    const QString name = request.value(QStringLiteral("name")).toString();
    if (name == QStringLiteral("busy")) {
      throw mitcad::ModelBusy();
    }
    return {{QStringLiteral("name"), name},
            {QStringLiteral("kind"), name == QStringLiteral("d1") ? QStringLiteral("model") : QStringLiteral("user")},
            {QStringLiteral("expression"), name == QStringLiteral("width") ? QStringLiteral("40 mm") : QStringLiteral("2 mm")},
            {QStringLiteral("uses"), name == QStringLiteral("width") ? widthUses() : QJsonArray()}};
  };
}

void parametersTests() {
  Source s;
  makeSource(s);
  // A value with two parameters and the field's own: all three, asked as
  // the model's query.
  const QStringList names = mitcad::whereUsedParameters(s.source, QStringLiteral("width + gap"), QStringLiteral("d1"));
  CHECK(names == (QStringList{QStringLiteral("width"), QStringLiteral("gap"), QStringLiteral("d1")}));
  CHECK(s.lastRequest.value(QStringLiteral("query")).toString() == QStringLiteral("parameter_uses"));
  CHECK(s.lastRequest.value(QStringLiteral("own")).toString() == QStringLiteral("d1"));
  // No own parameter: none asked.
  mitcad::whereUsedParameters(s.source, QStringLiteral("20 mm"), QString());
  CHECK(!s.lastRequest.contains(QStringLiteral("own")));
  // A design that cannot answer now, and no source: nothing to choose.
  mitcad::ParameterSource busy = s.source;
  busy.query = [](const QJsonObject&) -> QJsonObject { throw mitcad::ModelBusy(); };
  CHECK(mitcad::whereUsedParameters(busy, QStringLiteral("width"), QString()).isEmpty());
  CHECK(mitcad::whereUsedParameters(mitcad::ParameterSource(), QStringLiteral("width"), QString()).isEmpty());
}

void dialogTests() {
  Source s;
  makeSource(s);
  {
    // A value that refers to two parameters: the first shown, the other
    // chosen; the rows as whereUsedRow words them.
    mitcad::WhereUsedDialog dialog(s.source, {QStringLiteral("width"), QStringLiteral("gap")});
    auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("whereUsedParameter"));
    auto* list = dialog.findChild<QTreeWidget*>(QStringLiteral("whereUsedList"));
    auto* empty = dialog.findChild<QLabel*>(QStringLiteral("whereUsedEmpty"));
    auto* summary = dialog.findChild<QLabel*>(QStringLiteral("whereUsedSummary"));
    CHECK(choice && list && empty && summary);
    if (!choice || !list || !empty || !summary) {
      return;
    }
    CHECK(choice->isEnabled() && choice->count() == 2);
    CHECK(dialog.parameter() == QStringLiteral("width"));
    CHECK(summary->text() == QStringLiteral("User parameter width = 40 mm"));
    CHECK(list->topLevelItemCount() == 4);
    CHECK(list->topLevelItem(0)->text(1) == QStringLiteral("Length dimension d1"));
    CHECK(list->topLevelItem(1)->text(3) == QStringLiteral("Through depth"));
    CHECK(empty->isHidden());
    // The unused one: an empty result that says so.
    dialog.showParameter(QStringLiteral("gap"));
    CHECK(dialog.parameter() == QStringLiteral("gap"));
    CHECK(list->topLevelItemCount() == 0);
    CHECK(!empty->isHidden());
    CHECK(empty->text() == QStringLiteral("Nothing in this design uses gap."));
    // And back: the same uses as before.
    choice->setCurrentIndex(0);
    CHECK(list->topLevelItemCount() == 4);
    dialog.reject();
  }
  {
    // One parameter: nothing to choose; a model parameter says so.
    mitcad::WhereUsedDialog dialog(s.source, {QStringLiteral("d1")});
    auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("whereUsedParameter"));
    auto* summary = dialog.findChild<QLabel*>(QStringLiteral("whereUsedSummary"));
    CHECK(choice && !choice->isEnabled());
    CHECK(summary && summary->text() == QStringLiteral("Model parameter d1 = 2 mm"));
  }
  {
    // A design that is computing: said in words, no list.
    mitcad::WhereUsedDialog dialog(s.source, {QStringLiteral("busy")});
    auto* list = dialog.findChild<QTreeWidget*>(QStringLiteral("whereUsedList"));
    auto* empty = dialog.findChild<QLabel*>(QStringLiteral("whereUsedEmpty"));
    CHECK(list && list->topLevelItemCount() == 0);
    CHECK(empty && !empty->isHidden() && empty->text().startsWith(QStringLiteral("Could not list the uses")));
  }
  // Only queries: the design was never asked to change.
  CHECK(s.changes == 0);
  CHECK(s.queries > 0);
}

// mitcad#5683: a joint's `offset` is named Z Offset as Joint's panel names
// it, beside X Offset and Y Offset; Joint Origin's, As-Built Joint's and
// other features' Offset stays Offset.
void jointOffsetTests() {
  using mitcad::whereUsedRow;
  const auto field = [](const char* owner, const char* type, const char* slot) {
    return use("field", {{QStringLiteral("owner"), QLatin1String(owner)},
                         {QStringLiteral("owner_type"), QLatin1String(type)},
                         {QStringLiteral("field"), QString::fromLatin1(slot).replace(QLatin1Char('_'), QLatin1Char(' '))},
                         {QStringLiteral("slot"), QLatin1String(slot)},
                         {QStringLiteral("parameter"), QStringLiteral("d2")},
                         {QStringLiteral("own"), true},
                         {QStringLiteral("expression"), QStringLiteral("gap")}});
  };
  CHECK(whereUsedRow(field("Joint1", "joint", "offset")).use == QStringLiteral("Z Offset (d2)"));
  CHECK(whereUsedRow(field("Joint1", "joint", "x_offset")).use == QStringLiteral("X Offset (d2)"));
  CHECK(whereUsedRow(field("Joint1", "joint", "y_offset")).use == QStringLiteral("Y Offset (d2)"));
  CHECK(whereUsedRow(field("JointOrigin1", "joint_origin", "offset")).use == QStringLiteral("Offset (d2)"));
  CHECK(whereUsedRow(field("AsBuiltJoint1", "as_built_joint", "offset")).use == QStringLiteral("Offset (d2)"));
  CHECK(whereUsedRow(field("Fillet1", "fillet", "offset")).use == QStringLiteral("Offset (d2)"));
}

int whereUsedTests() {
  rowTests();
  secondSideTests();
  airfoilTests();
  componentTests();
  languageTests();
  parametersTests();
  dialogTests();
  jointOffsetTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(whereUsedTests);
