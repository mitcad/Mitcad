// SPDX-License-Identifier: MIT
// The Wing panel's rows and its definition (commands/WingSections.hpp,
// mitcad#7196) on a command state, with the model's answers given here: the
// section edits themselves are the model's and tested there.
#include "UnitTests.hpp"
#include "commands/WingSections.hpp"
#include "framework/Command.hpp"
#include "framework/EditedRows.hpp"

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::EditedRows;
using mitcad::InputDef;
using namespace mitcad::cmd;

QString q(const char* text) { return QString::fromUtf8(text); }

bool isNear(double value, double expected) { return std::abs(value - expected) < 1e-9; }

// A model that answers a section edit with `answer`, or refuses it, and
// keeps what it was asked.
class WingModel : public CommandContext {
public:
  QJsonObject answer;
  mutable QJsonObject asked;

  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(q("query")).toString();
    if (name == q("evaluate")) {
      // The number a text starts with; 1 for a formula, none for an
      // unfinished one ("35 +").
      const QString text = query.value(q("expression")).toString();
      if (text.endsWith(QLatin1Char('+'))) {
        throw std::runtime_error("an unfinished formula");
      }
      bool number = false;
      const double value = text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
      return QJsonObject{{q("expression"), text}, {q("value"), number ? value : 1.0}};
    }
    if (name == q("parameters")) {
      return QJsonArray{
          QJsonObject{{q("name"), q("d1")}, {q("owner"), q("F1")}, {q("expression"), q("400 mm")}},
          QJsonObject{{q("name"), q("HalfSpan")}, {q("expression"), q("1000 mm")}}};
    }
    if (name == q("airfoil_profile")) {
      return QJsonObject{{q("designation"), QJsonValue()}};
    }
    if (name != q("wing_sections")) {
      throw std::runtime_error("not answered");
    }
    asked = query;
    if (answer.isEmpty()) {
      throw std::runtime_error("this section cannot be split there");
    }
    return answer;
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return {}; }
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
void evaluate(CommandState& state, const WingPanel& panel, const WingModel& model) {
  for (const InputDef& each : panel.inputs) {
    if (each.type != InputDef::Type::Value) {
      continue;
    }
    const QString text = state.text(each.id).trimmed();
    state.setValue(each.id, std::nan(""));
    if (text.isEmpty()) {
      state.setExpression(each.id, QString());
      continue;
    }
    try {
      const QJsonObject answer = model.queryObject({{q("query"), q("evaluate")}, {q("expression"), text}});
      state.setValue(each.id, answer.value(q("value")).toDouble());
      state.setExpression(each.id, text);
    } catch (const std::exception&) {
      // No value; the expression stays the last good one.
    }
  }
  panel.rows->evaluate(state, model, true);
}

void typeInto(CommandState& state, const WingPanel& panel, const WingModel& model, const char* id, const char* text) {
  state.setText(q(id), q(text));
  evaluate(state, panel, model);
}

// Whether a definition has every key the model's wing takes no default for
// (WingDef and WingSection in core/model/src/features/wing.rs).
bool complete(const QJsonObject& def) {
  for (const char* key : {"type", "root_chord", "root_profile", "operation"}) {
    if (!def.contains(q(key))) {
      return false;
    }
  }
  const QJsonArray sections = def.value(q("sections")).toArray();
  if (def.contains(q("span")) != sections.isEmpty() || def.value(q("operation")).toString().isEmpty()) {
    return false;
  }
  for (const QJsonValue& section : sections) {
    if (!section.toObject().contains(q("id")) || !section.toObject().contains(q("span"))) {
      return false;
    }
  }
  return true;
}

QJsonObject shape(const CommandState& state, const WingPanel& panel) {
  QJsonObject def;
  Built result;
  CHECK(addWingShape(def, state, *panel.rows, result));
  return def;
}

QJsonObject naca(const char* camber, const char* thickness) {
  return {{q("type"), q("naca_four_digit")},
          {q("camber_ratio"), q(camber)},
          {q("camber_position_ratio"), q("40 %")},
          {q("thickness_ratio"), q(thickness)}};
}

// The reference wing of mitcad#7196: three panels, both halves, a rounded
// tip.
QJsonObject reference() {
  return {
      {q("type"), q("wing")},
      {q("root_chord"), q("300 mm")},
      {q("incidence_angle"), q("2 deg")},
      {q("twist_axis_ratio"), q("25 %")},
      {q("root_profile"), naca("2 %", "15 %")},
      {q("trailing_edge"), QJsonObject{{q("type"), q("standard")}}},
      {q("sections"),
       QJsonArray{QJsonObject{{q("id"), q("p1")},
                              {q("name"), q("Inner")},
                              {q("station_name"), q("Station 1")},
                              {q("span"), q("400 mm")},
                              {q("sweep_angle"), q("0 deg")},
                              {q("dihedral_angle"), q("2 deg")},
                              {q("chord"), q("260 mm")},
                              {q("incidence_angle"), q("2 deg")},
                              {q("profile"), naca("2 %", "12 %")}},
                  QJsonObject{{q("id"), q("p2")},
                              {q("name"), q("Middle")},
                              {q("span"), q("350 mm")},
                              {q("sweep_angle"), q("10 deg")},
                              {q("sweep_reference_ratio"), q("0 %")},
                              {q("dihedral_angle"), q("5 deg")},
                              {q("chord"), q("200 mm")},
                              {q("twist_angle"), q("-2 deg")}},
                  QJsonObject{{q("id"), q("p3")},
                              {q("name"), q("Outer")},
                              {q("span"), q("250 mm")},
                              {q("sweep_angle"), q("25 deg")},
                              {q("dihedral_angle"), q("12 deg")},
                              {q("twist_angle"), q("-2 deg")},
                              {q("twist_axis_ratio"), q("30 %")},
                              {q("profile"), q("root")},
                              {q("trailing_edge"), QJsonObject{{q("type"), q("sharp")}}}}}},
      {q("wingtip"), QJsonObject{{q("type"), q("rounded")}, {q("extension"), q("20 mm")}}},
      {q("symmetry"), q("both")},
      {q("bodies"), q("panels")}};
}

// An elliptical chord distribution, a split's part with its two places.
QJsonObject arc(const char* start = nullptr, const char* end = nullptr) {
  QJsonObject distribution{{q("type"), q("elliptical")}};
  if (start != nullptr) {
    distribution.insert(q("start_ratio"), q(start));
    distribution.insert(q("end_ratio"), q(end));
  }
  return distribution;
}

QStringList ids(const CommandState& state, const WingPanel& panel) {
  QStringList result;
  for (int i = 0; i < panel.rows->count(state); ++i) {
    result << panel.rows->at(state, i).text(q("section_id"));
  }
  return result;
}

// One panel: the fields a wing always had and nothing else.
void singleTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  CommandState state = started(panel);
  CHECK(!wingHasSections(state) && panel.rows->count(state) == 1);
  const QJsonObject def = shape(state, panel);
  CHECK(QStringList(def.keys()) ==
        QStringList({q("dihedral_angle"), q("incidence_angle"), q("root_chord"), q("root_profile"), q("span"),
                     q("sweep_angle"), q("tip_chord"), q("trailing_edge"), q("twist_angle"), q("twist_axis_ratio")}));
  CHECK(def.value(q("span")) == q("200 mm") && def.value(q("tip_chord")) == q("40 mm"));
  // Its rows are the old ones; the list and what a section has beside them
  // are not shown.
  for (const char* id : {"root_chord", "tip_chord", "chord_distribution", "incidence_angle", "twist_angle",
                         "twist_axis_ratio", "trailing_edge", "add_section"}) {
    const InputDef* row = input(panel, id);
    CHECK(row != nullptr && (!row->visible || row->visible(state)));
  }
  for (const char* id : {"sections", "section_actions", "split_at", "section_name", "chord_as_before",
                         "sweep_reference", "angle_driver", "station_twist_axis_ratio", "root_name",
                         "root_station_chord", "root_trailing_edge", "copy_profile", "wing_bodies",
                         "chord_arc_start", "chord_arc_end", "wingtip_alignment", "wingtip_alignment_ratio"}) {
    const InputDef* row = input(panel, id);
    CHECK(row != nullptr && row->visible && !row->visible(state));
  }
  CHECK(input(panel, "tip_chord")->labelIn(state) == q("Tip Chord"));

  // Loaded: the feature's own values by their expressions, a tip chord left
  // out by the root's parameter.
  loadWingShape(state, *panel.rows,
                {{q("uid"), q("F1")}, {q("span"), q("d1")}, {q("root_chord"), q("HalfSpan")},
                 {q("root_profile"), naca("2 %", "12 %")}, {q("tip_profile"), naca("0 %", "10 %")}},
                model);
  CHECK(!wingHasSections(state) && panel.rows->count(state) == 1);
  CHECK(state.text(q("span")) == q("400 mm") && state.parameterName(q("span")) == q("d1"));
  CHECK(state.text(q("tip_chord")) == q("HalfSpan") && state.choice(q("tip_shape")) == q("own"));
  CHECK(state.text(q("tip_thickness_ratio")) == q("10 %") && !state.checked(q("chord_as_before")));
}

void sectionTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  CommandState state = started(panel);
  const QJsonObject wing = reference();
  loadWingShape(state, *panel.rows, wing, model);
  CHECK(wingHasSections(state) && panel.rows->count(state) == 3 && panel.rows->current(state) == 0);
  // The selected section and the root in rows of their own.
  CHECK(state.text(q("section_name")) == q("Inner") && state.text(q("span")) == q("400 mm"));
  CHECK(state.choice(q("angle_driver")) == q("incidence_angle"));
  CHECK(state.text(q("root_station_chord")) == q("300 mm") && input(panel, "root_chord")->visible != nullptr &&
        !input(panel, "root_chord")->visible(state));
  CHECK(input(panel, "tip_chord")->labelIn(state) == q("Outer Chord"));
  panel.rows->choose(state, 1);
  CHECK(state.choice(q("sweep_reference")) == q("leading") && state.choice(q("tip_shape")) == q("previous"));
  panel.rows->choose(state, 2);
  CHECK(state.checked(q("chord_as_before")) && state.checked(q("own_trailing_edge")));
  CHECK(state.choice(q("tip_shape")) == q("as_root") && state.text(q("station_twist_axis_ratio")) == q("30 %"));

  // Built again it is the definition loaded, whichever section is shown.
  QJsonObject def = shape(state, panel);
  def.insert(q("type"), q("wing"));
  CHECK(def == wing);

  // The root's row goes on to the value the definition has.
  state.setText(q("root_station_chord"), q("310 mm"));
  input(panel, "root_station_chord")->onChange(state, model);
  CHECK(shape(state, panel).value(q("root_chord")) == q("310 mm"));

  // Separate bodies are a new body's only.
  state.setChoice(q("operation"), q("join"));
  CHECK(!shape(state, panel).contains(q("bodies")));
}

void editTests() {
  const WingPanel panel = wingPanel({});
  WingModel model;
  CommandState state = started(panel);

  // Add Section of a single panel: the model's list, its new section shown.
  state.setText(q("span"), q("HalfSpan * 0.4"));
  state.setExpression(q("span"), q("HalfSpan * 0.4"));
  state.setParameterName(q("span"), q("d1"));
  evaluate(state, panel, model);
  const QJsonObject first{{q("id"), q("p1")},         {q("span"), q("HalfSpan * 0.4")},
                          {q("sweep_angle"), q("0 deg")}, {q("dihedral_angle"), q("0 deg")},
                          {q("twist_angle"), q("0 deg")}, {q("chord"), q("40 mm")}};
  const QJsonObject second{{q("id"), q("p2")}, {q("span"), q("150 mm")}};
  model.answer = {{q("def"), QJsonObject{{q("sections"), QJsonArray{first, second}}}}, {q("section"), q("p2")}};
  input(panel, "add_section")->onNoteEdit(0, state, model);
  CHECK(model.asked.value(q("op")) == q("add") && !model.asked.contains(q("section")));
  CHECK(model.asked.value(q("def")).toObject().value(q("span")) == q("HalfSpan * 0.4"));
  CHECK(complete(model.asked.value(q("def")).toObject()));
  CHECK(wingHasSections(state) && ids(state, panel) == QStringList({q("p1"), q("p2")}));
  CHECK(panel.rows->current(state) == 1 && state.text(q("span")) == q("150 mm"));
  CHECK(state.checked(q("chord_as_before")) && state.parameterName(q("span")).isEmpty());
  // The first section keeps its formula and its parameter.
  CHECK(panel.rows->at(state, 0).expression(q("span")) == q("HalfSpan * 0.4"));
  CHECK(panel.rows->at(state, 0).parameterName(q("span")) == q("d1"));
  CHECK(state.text(q("root_station_chord")) == q("60 mm"));
  evaluate(state, panel, model);

  // A refusal is told of by the actions' row until the shape changes, and
  // changes nothing.
  model.answer = {};
  const InputDef* actions = input(panel, "section_actions");
  typeInto(state, panel, model, "split_at", "120 %");
  actions->onNoteEdit(2, state, model);
  CHECK(model.asked.value(q("op")) == q("split") && model.asked.value(q("section")) == q("p2"));
  CHECK(model.asked.value(q("at_ratio")) == q("120 %"));
  CHECK(complete(model.asked.value(q("def")).toObject()));
  CHECK(ids(state, panel) == QStringList({q("p1"), q("p2")}));
  CHECK(!actions->noteFor(state).notice.isEmpty());
  typeInto(state, panel, model, "sweep_angle", "5 deg");
  CHECK(actions->noteFor(state).notice.isEmpty());

  // The order is the panel's own; the first and the last have no way on.
  CHECK(actions->noteFor(state).unavailable == QList<int>{6});
  actions->onNoteEdit(5, state, model);
  CHECK(ids(state, panel) == QStringList({q("p2"), q("p1")}) && panel.rows->current(state) == 0);
  CHECK(actions->noteFor(state).unavailable == QList<int>{5});
  actions->onNoteEdit(6, state, model);

  // Down to one section: the single panel's rows again.
  QJsonObject left = first;
  left.insert(q("profile"), q("root")); // as the list has it now
  model.answer = {{q("def"), QJsonObject{{q("sections"), QJsonArray{left}}}}, {q("section"), q("p1")}};
  actions->onNoteEdit(4, state, model);
  CHECK(!wingHasSections(state) && state.parameterName(q("span")) == q("d1"));
  CHECK(shape(state, panel).value(q("span")) == q("HalfSpan * 0.4") && !shape(state, panel).contains(q("sections")));
}

// A stored wing is the same after an edit without a change: its form, its
// bodies and its names.
void storedTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  const auto with = [](QJsonObject def, const char* key, const QJsonValue& value) {
    def.insert(q(key), value);
    return def;
  };
  const QJsonObject root{{q("type"), q("wing")},
                         {q("root_chord"), q("60 mm")},
                         {q("incidence_angle"), q("0 deg")},
                         {q("twist_axis_ratio"), q("25 %")},
                         {q("root_profile"), naca("2 %", "12 %")},
                         {q("trailing_edge"), QJsonObject{{q("type"), q("standard")}}}};
  const QJsonObject p1{{q("id"), q("p1")},          {q("span"), q("200 mm")},        {q("sweep_angle"), q("0 deg")},
                       {q("dihedral_angle"), q("0 deg")}, {q("twist_angle"), q("0 deg")}, {q("chord"), q("40 mm")}};
  QJsonObject flat = root;
  for (const char* key : {"span", "sweep_angle", "dihedral_angle", "twist_angle"}) {
    flat.insert(q(key), p1.value(q(key)));
  }
  flat.insert(q("tip_chord"), q("40 mm"));
  const auto listed = [&](const QJsonObject& section) { return with(root, "sections", QJsonArray{section}); };
  const auto kept = [&](const QJsonObject& stored) {
    CommandState state = started(panel);
    loadWingShape(state, *panel.rows, stored, model);
    evaluate(state, panel, model);
    return with(shape(state, panel), "type", q("wing"));
  };
  for (const QJsonObject& stored :
       {flat, with(flat, "root_name", q("Centre")), listed(p1), with(listed(p1), "bodies", q("panels")),
        listed(with(p1, "profile", q("root"))), listed(with(p1, "sweep_reference_ratio", q("25 %"))),
        listed(with(p1, "sweep_reference_ratio", q("100 %"))), listed(with(p1, "chord_distribution", arc())),
        listed(with(with(p1, "profile", q("root")), "chord_distribution", arc("0 %", "40 %"))),
        with(with(flat, "symmetry", q("both")), "bodies", q("halves"))}) {
    CHECK(kept(stored) == stored);
  }
  // The one panel as a body of its own: the list says so, and p1 keeps the
  // body's number and the slots of the old fields.
  CHECK(kept(with(flat, "bodies", q("panels"))) == with(listed(p1), "bodies", q("panels")));
}

bool shows(const CommandState& state, const WingPanel& panel, const char* id) {
  const InputDef* row = input(panel, id);
  CHECK(row != nullptr);
  return row != nullptr && (!row->visible || row->visible(state));
}

// An elliptical chord, of one panel and in a list, with and without the
// places on the arc that a split gives.
void arcTests() {
  const WingPanel panel = wingPanel({});
  WingModel model;
  const InputDef* distribution = input(panel, "chord_distribution");
  const auto choose = [&](CommandState& state, const char* type) {
    state.setChoice(q("chord_distribution"), q(type));
    distribution->onChange(state, model);
  };

  // A single panel stays one in the panel, and is sent as the section p1.
  CommandState state = started(panel);
  evaluate(state, panel, model);
  const QJsonObject linear = shape(state, panel);
  choose(state, "elliptical");
  CHECK(!wingHasSections(state) && !shows(state, panel, "chord_arc_start"));
  const QJsonObject def = shape(state, panel);
  const QJsonArray sections = def.value(q("sections")).toArray();
  CHECK(sections.size() == 1 && !def.contains(q("span")) && !def.contains(q("tip_chord")));
  const QJsonObject p1 = sections.at(0).toObject();
  CHECK(p1.value(q("id")) == q("p1") && p1.value(q("chord")) == q("40 mm"));
  CHECK(p1.value(q("chord_distribution")) == arc() && p1.value(q("profile")) == q("root"));
  CHECK(wingShapeText(state, *panel.rows).endsWith(q("tip as the root, elliptical chord")));
  choose(state, "linear");
  CHECK(shape(state, panel) == linear);

  // Stored, it opens as the single panel; another section makes a list.
  loadWingShape(state, *panel.rows, def, model);
  evaluate(state, panel, model);
  CHECK(!wingHasSections(state) && state.choice(q("chord_distribution")) == q("elliptical"));
  CHECK(shape(state, panel).value(q("sections")) == sections);
  model.answer = {{q("def"), QJsonObject{{q("sections"), QJsonArray{p1, QJsonObject{{q("id"), q("p2")},
                                                                                    {q("span"), q("150 mm")}}}}}},
                  {q("section"), q("p2")}};
  input(panel, "add_section")->onNoteEdit(0, state, model);
  CHECK(model.asked.value(q("def")).toObject().value(q("sections")).toArray() == sections);
  CHECK(wingHasSections(state) && state.choice(q("chord_distribution")) == q("linear"));
  CHECK(panel.rows->at(state, 0).choice(q("chord_distribution")) == q("elliptical"));

  // The two parts of a split keep their places on the arc through the
  // edits of the panel; Linear drops one part's.
  QJsonObject wing = reference();
  QJsonArray parts = wing.value(q("sections")).toArray();
  for (int i = 1; i < 3; ++i) {
    QJsonObject part = parts.at(i).toObject();
    part.insert(q("chord_distribution"), i == 1 ? arc("0 %", "40 %") : arc("40 %", "100 %"));
    parts.replace(i, part);
  }
  wing.insert(q("sections"), parts);
  loadWingShape(state, *panel.rows, wing, model);
  evaluate(state, panel, model);
  CHECK(!shows(state, panel, "chord_arc_start"));
  panel.rows->choose(state, 2);
  CHECK(shows(state, panel, "chord_arc_start") && shows(state, panel, "chord_arc_end"));
  CHECK(state.text(q("chord_arc_start")) == q("40 %") && state.text(q("chord_arc_end")) == q("100 %"));
  const auto kept = [&](int section) {
    return shape(state, panel).value(q("sections")).toArray().at(section).toObject().value(q("chord_distribution"));
  };
  typeInto(state, panel, model, "span", "260 mm");
  panel.rows->choose(state, 1);
  CHECK(kept(1) == arc("0 %", "40 %") && kept(2) == arc("40 %", "100 %"));
  typeInto(state, panel, model, "chord_arc_end", "Share");
  CHECK(kept(1) == arc("0 %", "Share"));
  CHECK(wingShapeText(state, *panel.rows).contains(q(", 2 elliptical, wingtip rounded")));
  choose(state, "linear");
  CHECK(kept(1).isUndefined() && kept(2) == arc("40 %", "100 %"));
  choose(state, "elliptical");
  CHECK(kept(1) == arc() && !shows(state, panel, "chord_arc_end"));
}

// The tip's end on a line of the last panel.
void alignmentTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  CommandState state = started(panel);
  const auto tip = [&] {
    evaluate(state, panel, model);
    return shape(state, panel).value(q("wingtip")).toObject();
  };
  const auto automatic = [&](const char* id) { return input(panel, id)->autoText(state, model); };

  state.setChoice(q("wingtip"), q("elliptical"));
  state.setText(q("wingtip_termination_ratio"), q("70 %"));
  CHECK(shows(state, panel, "wingtip_alignment") && !shows(state, panel, "wingtip_alignment_ratio"));
  CHECK(tip() == QJsonObject({{q("type"), q("elliptical")}, {q("termination_ratio"), q("70 %")}}));
  // One of the two says where the end is.
  state.setChoice(q("wingtip_alignment"), q("quarter_chord"));
  CHECK(!shows(state, panel, "wingtip_termination_ratio"));
  const QJsonObject quarter{{q("type"), q("quarter_chord")}};
  CHECK(tip() == QJsonObject({{q("type"), q("elliptical")}, {q("alignment"), quarter}}));
  CHECK(wingShapeText(state, *panel.rows).endsWith(q("wingtip elliptical on quarter_chord")));

  // Raked: its sweep is from the line then.
  state.setChoice(q("wingtip"), q("raked"));
  const InputDef* sweep = input(panel, "wingtip_sweep_angle");
  CHECK(tip() == QJsonObject({{q("type"), q("raked")}, {q("alignment"), quarter}}));
  CHECK(automatic("wingtip_sweep_angle") == q("0°") && sweep->tooltipFor(state).contains(q("Tip Alignment")));
  state.setChoice(q("wingtip_alignment"), q("none"));
  CHECK(automatic("wingtip_sweep_angle") == q("45°") && !sweep->tooltipFor(state).contains(q("Tip Alignment")));
  CHECK(tip() == QJsonObject({{q("type"), q("raked")}}));

  // A share of its own, by a formula; a type without such a point keeps it
  // for the next one that has it.
  state.setChoice(q("wingtip"), q("pointed"));
  state.setChoice(q("wingtip_alignment"), q("custom"));
  CHECK(shows(state, panel, "wingtip_alignment_ratio"));
  state.setText(q("wingtip_alignment_ratio"), q("Share / 2"));
  const QJsonObject share{{q("type"), q("custom")}, {q("chord_ratio"), q("Share / 2")}};
  CHECK(tip().value(q("alignment")) == share);
  state.setChoice(q("wingtip"), q("rounded"));
  CHECK(!shows(state, panel, "wingtip_alignment") && !shows(state, panel, "wingtip_alignment_ratio"));
  CHECK(tip() == QJsonObject({{q("type"), q("rounded")}}));
  state.setChoice(q("wingtip"), q("pointed"));
  CHECK(tip().value(q("alignment")) == share);

  // Stored and opened again, each as it was.
  for (const QJsonObject& line : {quarter, share, QJsonObject{{q("type"), q("trailing_edge")}}, QJsonObject()}) {
    QJsonObject stored{{q("type"), q("raked")}, {q("chord_ratio"), q("60 %")}};
    if (!line.isEmpty()) {
      stored.insert(q("alignment"), line);
    }
    QJsonObject wing = reference();
    wing.insert(q("wingtip"), stored);
    loadWingShape(state, *panel.rows, wing, model);
    CHECK(wingTipAligned(state) == !line.isEmpty() && tip() == stored);
  }
}

// One name for a section in the table, the view and the messages.
void nameTests() {
  WingHooks hooks;
  WingPanel panel;
  hooks.sectionPlaces = [&panel](const CommandState& state, const CommandContext&) {
    QJsonArray panels;
    for (const char* id : {"p1", "p2", "p3"}) {
      panels.append(QJsonObject{{q("id"), q(id)},
                                {q("station"), QJsonArray{QJsonArray{1.0, 0.0, 0.0}, QJsonArray{0.0, 0.0, 0.0}}}});
    }
    return wingSectionPlaces(state, *panel.rows, {{q("panels"), panels}});
  };
  panel = wingPanel(hooks);
  const WingModel model;
  CommandState state = started(panel);
  // As after an insert before the second section: the new one has the
  // highest number.
  QJsonArray sections;
  for (const char* id : {"p1", "p3", "p2"}) {
    sections.append(QJsonObject{{q("id"), q(id)}, {q("span"), q("100 mm")}, {q("chord"), q("50 mm")}});
  }
  QJsonObject wing = reference();
  wing.insert(q("sections"), sections);
  loadWingShape(state, *panel.rows, wing, model);
  evaluate(state, panel, model);
  const InputDef* table = input(panel, "sections");
  const InputDef* actions = input(panel, "section_actions");
  const auto lines = table->choicesIn(state);
  const std::vector<mitcad::Manipulator> marks = table->toggles(state, model, {});
  CHECK(lines.size() == 3 && marks.size() == 3);
  if (lines.size() == 3 && marks.size() == 3) {
    CHECK(lines[0].second.startsWith(q("1\tPanel 1\t")) && marks[0].text == q("1"));
    CHECK(lines[1].second.startsWith(q("3\tPanel 3\t")) && marks[1].text == q("3"));
    CHECK(lines[2].second.startsWith(q("2\tPanel 2\t")) && marks[2].text == q("2"));
  }
  CHECK(panel.rows->nameOf(state, 1) == q("Panel 3"));
  panel.rows->choose(state, 1);
  CHECK(actions->noteFor(state).text == q("Panel 3, 2 of 3") && actions->noteFor(state).oneLine);
  state.setText(q("section_name"), q("Break"));
  CHECK(panel.rows->nameOf(state, 1) == q("Break"));
  CHECK(table->choicesIn(state).at(1).second.startsWith(q("3\tBreak\t")));
  // A split's chord as its value box shows it, whole in the field; a formula
  // stays one.
  state.setText(q("tip_chord"), q("246.37369989509 mm"));
  CHECK(table->choicesIn(state).at(1).second.endsWith(q("\t100 mm\t246.3737 mm")));
  CHECK(state.text(q("tip_chord")) == q("246.37369989509 mm"));
  state.setText(q("tip_chord"), q("9.70000000001 in"));
  CHECK(table->choicesIn(state).at(1).second.endsWith(q("\t9.7 in")));
  state.setText(q("tip_chord"), q("Chord * 0.12345"));
  CHECK(table->choicesIn(state).at(1).second.endsWith(q("\tChord * 0.123\u2026")));
}

// A field whose text is no value stops an edit and keeps the text.
void refusalTests() {
  const WingPanel panel = wingPanel({});
  WingModel model;
  CommandState state = started(panel);
  loadWingShape(state, *panel.rows, reference(), model);
  evaluate(state, panel, model);
  const InputDef* actions = input(panel, "section_actions");
  const auto refused = [&](int action, const char* text) {
    model.asked = {};
    actions->onNoteEdit(action, state, model);
    return model.asked.isEmpty() && actions->noteFor(state).notice == q(text);
  };
  // The selected section's, until the field has another text.
  panel.rows->choose(state, 1);
  typeInto(state, panel, model, "span", "35 +");
  CHECK(refused(1, "Middle, Span: check the value."));
  CHECK(state.text(q("span")) == q("35 +") && panel.rows->count(state) == 3);
  typeInto(state, panel, model, "span", "350 mm");
  CHECK(actions->noteFor(state).notice.isEmpty());
  // Another section's, which stays as typed too.
  typeInto(state, panel, model, "span", "35 +");
  panel.rows->choose(state, 0);
  CHECK(refused(3, "Middle, Span: check the value."));
  CHECK(panel.rows->at(state, 1).text(q("span")) == q("35 +"));
  // It can go with its field.
  panel.rows->choose(state, 1);
  model.asked = {};
  actions->onNoteEdit(4, state, model);
  CHECK(model.asked.value(q("op")) == q("remove"));
  typeInto(state, panel, model, "span", "350 mm");
  // The root's, and Split At for Split alone.
  typeInto(state, panel, model, "root_station_chord", "30 +");
  CHECK(refused(0, "Root Chord: check the value."));
  typeInto(state, panel, model, "root_station_chord", "300 mm");
  typeInto(state, panel, model, "split_at", "4 +");
  CHECK(refused(2, "Split At: check the value."));
  model.asked = {};
  actions->onNoteEdit(1, state, model);
  CHECK(model.asked.value(q("op")) == q("insert"));
}

// The lengths of an airfoil file's note are of the chord the station has,
// with Same Chord as Before the one before it.
void fileNoteTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  CommandState state = started(panel);
  QJsonObject wing = reference();
  QJsonArray sections = wing.value(q("sections")).toArray();
  QJsonObject outer = sections.at(2).toObject();
  outer.insert(q("profile"), QJsonObject{{q("type"), q("file")},
                                         {q("name"), q("TIP")},
                                         {q("points"), 61},
                                         {q("deviation"), 1.2e-5},
                                         {q("upper"), QJsonArray()},
                                         {q("lower"), QJsonArray()}});
  sections.replace(2, outer);
  wing.insert(q("sections"), sections);
  loadWingShape(state, *panel.rows, wing, model);
  panel.rows->choose(state, 1);
  typeInto(state, panel, model, "tip_chord", "300 mm");
  panel.rows->choose(state, 2);
  const InputDef* note = input(panel, "tip_file_section");
  CHECK(note != nullptr && state.checked(q("chord_as_before")));
  // 300 mm times 0.000012, not the 200 mm the section was loaded with.
  CHECK(note != nullptr && note->noteFor(state).text.contains(q("within 0.0036\u00a0mm")));
  state.setChecked(q("chord_as_before"), false);
  typeInto(state, panel, model, "tip_chord", "100 mm");
  CHECK(note != nullptr && note->noteFor(state).text.contains(q("within 0.0012\u00a0mm")));
}

// The stations' places: independent of the panel's code, by hand from the
// tangents of the angles.
void stationTests() {
  const WingPanel panel = wingPanel({});
  const WingModel model;
  CommandState state = started(panel);
  loadWingShape(state, *panel.rows, reference(), model);
  const double degree = std::acos(-1.0) / 180.0;
  const auto set = [&](double span, double sweep, double dihedral, double chord) {
    state.setValue(q("span"), span);
    state.setValue(q("sweep_angle"), sweep * degree);
    state.setValue(q("dihedral_angle"), dihedral * degree);
    state.setValue(q("tip_chord"), chord);
  };
  state.setValue(q("root_chord"), 300.0);
  set(400, 0, 2, 260);
  panel.rows->choose(state, 1);
  set(350, 10, 5, 200);
  panel.rows->choose(state, 2);
  set(250, 25, 12, 1);
  const std::vector<WingStation> stations = wingStations(state, *panel.rows);
  CHECK(stations.size() == 4);
  CHECK(isNear(stations[1].x, 0.0) && isNear(stations[1].z, 400.0) && isNear(stations[1].chord, 260.0));
  // 400 tan 2 degrees.
  CHECK(std::abs(stations[1].y - 13.968308) < 1e-5);
  // Swept at its leading edge: 350 tan 10 degrees less a quarter of the
  // chords' difference, 61.714443 - 15.
  CHECK(std::abs(stations[2].x - 46.714443) < 1e-5);
  // The last section has the chord before.
  CHECK(isNear(stations[3].z, 1000.0) && isNear(stations[3].chord, 200.0));
  // And 250 tan 25 degrees, 116.576915, further aft.
  CHECK(std::abs(stations[3].x - 163.291358) < 1e-5);
}

// A click on a section's number in the view: the numbers by the ids of the
// model's answer, at the leading edges.
void viewTests() {
  const WingModel model;
  WingPanel panel;
  WingHooks hooks;
  // A station as `wing_info` gives it, closed from its trailing edge.
  const auto station = [](double z) {
    QJsonArray line;
    for (const double x : {30.0, 0.0, -10.0, 0.0, 30.0}) {
      line.append(QJsonArray{x, 0.0, z});
    }
    return line;
  };
  // Not in the panel's order, and one the panel does not have.
  const QJsonObject info{
      {q("panels"), QJsonArray{QJsonObject{{q("id"), q("p3")}, {q("station"), station(1000.0)}},
                               QJsonObject{{q("id"), q("p1")}, {q("station"), station(400.0)}},
                               QJsonObject{{q("id"), q("p9")}, {q("station"), station(5.0)}},
                               QJsonObject{{q("id"), q("p2")}, {q("station"), station(750.0)}}}}};
  hooks.sectionPlaces = [&panel, &info](const CommandState& state, const CommandContext&) {
    return wingSectionPlaces(state, *panel.rows, info);
  };
  panel = wingPanel(hooks);
  CommandState state = started(panel);
  loadWingShape(state, *panel.rows, reference(), model);
  const InputDef* table = input(panel, "sections");
  CHECK(table != nullptr && table->toggles && table->onToggle);
  if (table == nullptr || !table->toggles || !table->onToggle) {
    return;
  }
  CHECK(table->fittedText == 1); // the panel's name, not the widest column
  const std::vector<mitcad::Manipulator> marks = table->toggles(state, model, {});
  CHECK(marks.size() == 3);
  if (marks.size() == 3) {
    CHECK(marks[0].on && !marks[1].on && !marks[2].on);
    CHECK(marks[0].text == q("1") && marks[1].text == q("2") && marks[2].text == q("3"));
    CHECK(isNear(marks[1].origin.X(), -10.0) && isNear(marks[1].origin.Z(), 750.0));
    // The dot stands before the leading edge, away from the chord's handle.
    CHECK(marks[1].standOff > 0.0 && isNear(marks[1].direction.X(), -1.0));
    const QJsonObject before = shape(state, panel);
    table->onToggle(marks[2].element, state);
    CHECK(state.text(q("section_name")) == q("Outer") && state.text(q("section_id")) == q("p3"));
    table->onToggle(marks[1].element, state);
    CHECK(state.text(q("section_name")) == q("Middle"));
    CHECK(shape(state, panel) == before); // selecting changes no value
  }
  // Values that make no wing: no numbers.
  CHECK(wingSectionPlaces(state, *panel.rows, {{q("error"), q("the span is zero")}}).empty());
}

} // namespace

int wingSectionsTests() {
  failures = 0;
  singleTests();
  sectionTests();
  editTests();
  storedTests();
  arcTests();
  alignmentTests();
  nameTests();
  refusalTests();
  fileNoteTests();
  stationTests();
  viewTests();
  if (failures == 0) {
    std::printf("wing sections tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(wingSectionsTests);
