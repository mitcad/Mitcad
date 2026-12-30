// SPDX-License-Identifier: MIT
// The Wing panel's guided wingtips, winglets and transitions between its
// sections (commands/WingSections.hpp, mitcad#7785) on a command state. The
// shapes are the model's and tested there.
#include "UnitTests.hpp"
#include "commands/WingSections.hpp"
#include "framework/Command.hpp"
#include "framework/EditedRows.hpp"

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_tip_shapes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::InputDef;
using mitcad::Selection;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using namespace mitcad::cmd;

QString q(const char* text) { return QString::fromUtf8(text); }

// A model that knows the number a text starts with.
class ValueModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(q("query")).toString();
    if (name == q("evaluate")) {
      const QString text = query.value(q("expression")).toString();
      bool number = false;
      const double value = text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
      return QJsonObject{{q("expression"), text}, {q("value"), number ? value : 1.0}};
    }
    if (name == q("parameters")) {
      return QJsonArray();
    }
    if (name == q("airfoil_profile")) {
      return QJsonObject{{q("designation"), QJsonValue()}};
    }
    throw std::runtime_error("not answered");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
};

const InputDef* input(const WingPanel& panel, const char* id) {
  for (const InputDef& each : panel.inputs) {
    if (each.id == q(id)) {
      return &each;
    }
  }
  return nullptr;
}

bool shows(const CommandState& state, const WingPanel& panel, const char* id) {
  const InputDef* row = input(panel, id);
  CHECK(row != nullptr);
  return row != nullptr && (!row->visible || row->visible(state));
}

// The panel as the session starts it.
CommandState started(const WingPanel& panel) {
  CommandState state;
  for (const InputDef& each : panel.inputs) {
    if (each.type == InputDef::Type::Choice) {
      state.setChoice(each.id, each.defaultChoice);
    } else if (each.type == InputDef::Type::Value || each.type == InputDef::Type::Text) {
      state.setText(each.id, each.defaultText);
    }
  }
  state.setChoice(q("operation"), q("new_body"));
  panel.rows->start(state);
  startWing(state, *panel.rows);
  return state;
}

// Every value from its text, as the session evaluates them.
void evaluate(CommandState& state, const WingPanel& panel, const ValueModel& model) {
  for (const InputDef& each : panel.inputs) {
    if (each.type != InputDef::Type::Value) {
      continue;
    }
    const QString text = state.text(each.id).trimmed();
    state.setValue(each.id, std::nan(""));
    state.setExpression(each.id, text);
    if (!text.isEmpty()) {
      const QJsonObject answer = model.queryObject({{q("query"), q("evaluate")}, {q("expression"), text}});
      state.setValue(each.id, answer.value(q("value")).toDouble());
    }
  }
  panel.rows->evaluate(state, model, true);
}

QJsonObject naca(const char* camber, const char* thickness) {
  return {{q("type"), q("naca_four_digit")},
          {q("camber_ratio"), q(camber)},
          {q("camber_position_ratio"), q("40 %")},
          {q("thickness_ratio"), q(thickness)}};
}

QJsonObject with(QJsonObject def, const char* key, const QJsonValue& value) {
  def.insert(q(key), value);
  return def;
}

QJsonObject section(const char* id, const char* chord) {
  return {{q("id"), q(id)},
          {q("span"), q("200 mm")},
          {q("sweep_angle"), q("0 deg")},
          {q("dihedral_angle"), q("0 deg")},
          {q("chord"), q(chord)},
          {q("twist_angle"), q("0 deg")}};
}

// A wing of three panels, the last chord 80 mm.
QJsonObject listed() {
  return {{q("type"), q("wing")},
          {q("root_chord"), q("120 mm")},
          {q("incidence_angle"), q("0 deg")},
          {q("twist_axis_ratio"), q("25 %")},
          {q("root_profile"), naca("2 %", "12 %")},
          {q("trailing_edge"), QJsonObject{{q("type"), q("standard")}}},
          {q("sections"), QJsonArray{section("p1", "110 mm"), section("p2", "100 mm"), section("p3", "80 mm")}}};
}

// What the panel makes of its state; empty with `result` told when it makes
// none.
QJsonObject shape(CommandState& state, const WingPanel& panel, const ValueModel& model, Built* result = nullptr) {
  evaluate(state, panel, model);
  QJsonObject def;
  Built refused;
  if (!addWingShape(def, state, *panel.rows, refused)) {
    CHECK(result != nullptr && def.isEmpty());
    if (result != nullptr) {
      *result = refused;
    }
    return {};
  }
  return with(def, "type", q("wing"));
}

CommandState loaded(const QJsonObject& stored, const WingPanel& panel, const ValueModel& model) {
  CommandState state = started(panel);
  loadWingShape(state, *panel.rows, stored, model);
  return state;
}

// A winglet's values stand in rows of their own, and what is left out has
// the default the wing gives it.
void wingletTests() {
  const WingPanel panel = wingPanel({});
  const ValueModel model;
  const char* const own[] = {"wingtip_winglet_height",    "wingtip_winglet_cant_angle",
                             "wingtip_winglet_sweep_angle", "wingtip_winglet_toe_angle",
                             "wingtip_winglet_chord",     "wingtip_winglet_twist_angle",
                             "wingtip_winglet_junction_radius"};
  const char* const others[] = {"wingtip_extension", "wingtip_height", "wingtip_sweep_angle", "wingtip_alignment",
                                "wingtip_leading_guide", "wingtip_trailing_guide"};

  // The tip's extension and height are no winglet's.
  CommandState state = loaded(listed(), panel, model);
  state.setChoice(q("wingtip"), q("raked"));
  state.setText(q("wingtip_height"), q("3 mm"));
  state.setText(q("wingtip_sweep_angle"), q("40 deg"));
  for (const char* id : own) {
    CHECK(!shows(state, panel, id));
  }
  CHECK(!shows(state, panel, "wingtip_end_shape"));
  state.setChoice(q("wingtip"), q("winglet"));
  for (const char* id : own) {
    CHECK(shows(state, panel, id));
  }
  for (const char* id : others) {
    CHECK(!shows(state, panel, id));
  }
  CHECK(shows(state, panel, "wingtip_end_shape") && shows(state, panel, "wingtip_separate_body"));
  CHECK(shape(state, panel, model).value(q("wingtip")) == QJsonObject({{q("type"), q("winglet")}}));

  // As docs/wings.md has them, of the last station's 80 mm.
  const QString space = QChar(0x00a0);
  const auto automatic = [&](const char* id) { return input(panel, id)->autoText(state, model); };
  CHECK(automatic("wingtip_winglet_height") == q("80") + space + q("mm"));
  CHECK(automatic("wingtip_winglet_chord") == q("40") + space + q("mm"));
  CHECK(automatic("wingtip_winglet_junction_radius") == q("12") + space + q("mm"));
  CHECK(automatic("wingtip_winglet_cant_angle") == q("90°") && automatic("wingtip_winglet_sweep_angle") == q("30°"));
  CHECK(automatic("wingtip_winglet_toe_angle") == q("0°") && automatic("wingtip_winglet_twist_angle") == q("0°"));

  // Stored ones open and are built again as they were.
  const QJsonObject tip{{q("type"), q("winglet")},          {q("height"), q("70 mm")},
                        {q("cant_angle"), q("-60 deg")},    {q("sweep_angle"), q("20 deg")},
                        {q("toe_angle"), q("2 deg")},       {q("chord"), q("30 mm")},
                        {q("twist_angle"), q("-1 deg")},    {q("junction_radius"), q("Bend / 2")},
                        {q("profile"), naca("0 %", "9 %")}, {q("separate_body"), true}};
  for (const QJsonObject& stored : {tip, with(tip, "profile", q("root")), QJsonObject{{q("type"), q("winglet")}}}) {
    const QJsonObject wing = with(with(listed(), "wingtip", stored), "symmetry", q("both"));
    state = loaded(wing, panel, model);
    CHECK(wingShapeShowable(wing));
    CHECK(state.text(q("wingtip_height")).isEmpty() && shape(state, panel, model) == wing);
  }
  // Back to a raked one, its values are not the winglet's.
  state = loaded(with(listed(), "wingtip", tip), panel, model);
  state.setChoice(q("wingtip"), q("raked"));
  const QJsonObject raked{{q("type"), q("raked")}, {q("separate_body"), true}};
  CHECK(shape(state, panel, model).value(q("wingtip")) == raked);
}

SelectionItem curve(const char* id) { return {SelectKind::SketchCurve, q("F2"), q(id), q("arc")}; }

QJsonObject pathTo(const QString& id) {
  return {{q("sketch"), q("F2")}, {q("curves"), QJsonArray{id}}};
}

// The two curves are asked for one after the other; what the picks give is
// what the definition has.
void guidedTests() {
  WingHooks hooks;
  hooks.path = [](const Selection& picked, Built& error, const QString& row, const CommandContext&) -> QJsonValue {
    if (picked.size() > 1) {
      error = Built::failure(q("the curves do not meet"), row);
      return QJsonValue();
    }
    return pathTo(picked.first().name);
  };
  const WingPanel panel = wingPanel(hooks);
  const ValueModel model;
  CommandState state = loaded(listed(), panel, model);
  const auto pick = [&](const char* id, const Selection& picked) {
    state.setItems(q(id), picked);
    input(panel, id)->onChange(state, model);
  };
  CHECK(!shows(state, panel, "wingtip_leading_guide"));
  state.setChoice(q("wingtip"), q("guided"));
  CHECK(shows(state, panel, "wingtip_leading_guide") && shows(state, panel, "wingtip_trailing_guide"));
  CHECK(shows(state, panel, "wingtip_end_shape") && !shows(state, panel, "wingtip_winglet_height") &&
        !shows(state, panel, "wingtip_extension"));

  Built result;
  shape(state, panel, model, &result);
  CHECK(result.asks && result.input == q("wingtip_leading_guide") && result.error.contains(q("leading edge")));
  pick("wingtip_leading_guide", {curve("c1")});
  shape(state, panel, model, &result);
  CHECK(result.asks && result.input == q("wingtip_trailing_guide") && result.error.contains(q("trailing edge")));
  pick("wingtip_trailing_guide", {curve("c2")});
  const QJsonObject tip{{q("type"), q("guided")},
                        {q("leading_guide"), pathTo(q("c1"))},
                        {q("trailing_guide"), pathTo(q("c2"))}};
  CHECK(shape(state, panel, model).value(q("wingtip")) == tip);

  // Picks that are no path say so, at their row; without them it asks again.
  pick("wingtip_leading_guide", {curve("c1"), curve("c3")});
  shape(state, panel, model, &result);
  CHECK(!result.asks && result.input == q("wingtip_leading_guide") && result.error == q("the curves do not meet"));
  pick("wingtip_leading_guide", {});
  shape(state, panel, model, &result);
  CHECK(result.asks && result.input == q("wingtip_leading_guide"));

  // Stored guides stay as they are stored, also in a form the picks do not
  // have, until the picks change.
  const QJsonObject chained{{q("sketch"), q("F3")}, {q("curves"), QJsonArray{q("c4")}}, {q("chain"), true}};
  const QJsonObject drawn{{q("sketch"), q("F4")}, {q("region"), q("r{c1}")}};
  for (const QJsonValue& end : {QJsonValue(), QJsonValue(q("root")), QJsonValue(naca("0 %", "8 %")),
                                QJsonValue(drawn)}) {
    QJsonObject stored = with(tip, "leading_guide", chained);
    if (!end.isNull()) {
      stored.insert(q("profile"), end);
    }
    const QJsonObject wing = with(listed(), "wingtip", stored);
    state = loaded(wing, panel, model);
    CHECK(wingShapeShowable(wing) && shape(state, panel, model) == wing);
    CHECK(shows(state, panel, "wingtip_sketch_profile") == (end == QJsonValue(drawn)));
  }
  pick("wingtip_leading_guide", {curve("c5")});
  CHECK(shape(state, panel, model).value(q("wingtip")).toObject().value(q("leading_guide")) == pathTo(q("c5")));

  // A drawn end is asked for like the guides.
  state.setItems(q("wingtip_sketch_profile"), {});
  shape(state, panel, model, &result);
  CHECK(result.asks && result.input == q("wingtip_sketch_profile"));
}

// A section's transition is the one to the next section: the last has none.
void transitionTests() {
  const WingPanel panel = wingPanel({});
  const ValueModel model;
  QJsonObject wing = listed();
  wing.insert(q("sections"), QJsonArray{with(section("p1", "110 mm"), "transition", q("tangent")),
                                        with(section("p2", "100 mm"), "transition", q("smooth")),
                                        section("p3", "80 mm")});
  CommandState state = loaded(wing, panel, model);
  CHECK(shape(state, panel, model) == wing);
  CHECK(shows(state, panel, "transition") && state.choice(q("transition")) == q("tangent"));
  panel.rows->choose(state, 1);
  CHECK(shows(state, panel, "transition") && state.choice(q("transition")) == q("smooth"));
  // A break is what a section without a word has.
  state.setChoice(q("transition"), q("break"));
  const QJsonArray sections = shape(state, panel, model).value(q("sections")).toArray();
  CHECK(sections.at(0).toObject().value(q("transition")) == q("tangent"));
  CHECK(sections.at(1).toObject() == section("p2", "100 mm"));
  panel.rows->choose(state, 2);
  CHECK(!shows(state, panel, "transition") && state.choice(q("transition")) == q("break"));

  // A single panel has none; a stored one that says it stays a list.
  CHECK(!shows(started(panel), panel, "transition"));
  const QJsonObject one =
      with(listed(), "sections", QJsonArray{with(section("p1", "110 mm"), "transition", q("smooth"))});
  state = loaded(one, panel, model);
  CHECK(wingHasSections(state) && shape(state, panel, model) == one);
}

} // namespace

int wingTipShapesTests() {
  failures = 0;
  wingletTests();
  guidedTests();
  transitionTests();
  if (failures == 0) {
    std::printf("wing tip shapes tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(wingTipShapesTests);
