// SPDX-License-Identifier: MIT
// What the Wing Structure panel has beside ribs and spars
// (commands/WingStructureParts.hpp, mitcad#7785) on a command state, with the
// model's answers given here: the definition of every field made and loaded
// back, what a new entry starts with, what a missing thing says, the entries'
// buttons, the body numbers, and what the views, the marks, a refusal and a
// finding show.
#include "UnitTests.hpp"
#include "commands/WingStructureInputs.hpp"
#include "commands/WingStructureParts.hpp"
#include "framework/Command.hpp"
#include "framework/EditedRows.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <stdexcept>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_structure_parts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Built;
using mitcad::CommandContext;
using mitcad::CommandDef;
using mitcad::CommandState;
using mitcad::EditedRows;
using mitcad::InputDef;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using namespace mitcad::cmd;
using namespace mitcad::cmd::wingstructure;

QString q(const char* text) { return QString::fromUtf8(text); }

class PartsModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(q("query")).toString();
    if (name == q("evaluate")) {
      return QJsonObject{{q("expression"), query.value(q("expression"))}, {q("value"), 1.0}};
    }
    if (name == q("parameters")) {
      // One of the edited feature's own, with a name others may use.
      return QJsonArray{QJsonObject{{q("name"), q("d7")}, {q("owner"), q("F2")}, {q("expression"), q("0 mm")}}};
    }
    throw std::runtime_error("not answered");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
};

// Profiles of the sketch F9 are of another component.
WingStructurePaths testPaths() {
  WingStructurePaths paths;
  paths.refusesProfile = [](const SelectionItem& profile) {
    return profile.owner == q("F9") ? q("Pick another one.") : QString();
  };
  return paths;
}

QJsonObject built(const WingStructurePanel& panel, const CommandState& state) {
  const Built result = panel.build(state, testPaths());
  if (!result.error.isEmpty()) {
    std::fprintf(stderr, "wing_structure_parts.cpp: %s\n", qPrintable(result.error));
    ++failures;
  }
  return result.def;
}

QJsonObject entry(const QJsonObject& def, const char* list, int index) {
  return def.value(q(list)).toArray().at(index).toObject();
}

CommandState started(const WingStructurePanel& panel) {
  WingSource source;
  source.uid = q("F1");
  source.panels = {{q("p1"), q("Inner")}, {q("p2"), q("Outer")}};
  source.rootChord = 300.0;
  panel.shared().source = source;
  CommandDef def;
  def.inputs = panel.inputs();
  CommandState state = def.initialState();
  for (const auto& rows : panel.rows()) {
    rows->start(state);
  }
  panel.start(state);
  return state;
}

const InputDef* inputOf(const QVector<InputDef>& inputs, const QString& id) {
  for (const InputDef& input : inputs) {
    if (input.id == id) {
      return &input;
    }
  }
  std::fprintf(stderr, "wing_structure_parts.cpp: no input %s\n", qPrintable(id));
  ++failures;
  return nullptr;
}

// A button of a list's note: 0 adds, 1 duplicates, 2 removes.
void act(const WingStructurePanel& panel, CommandState& state, const QString& list, int action) {
  const PartsModel model;
  const QVector<InputDef> inputs = panel.inputs();
  if (const InputDef* note = inputOf(inputs, list + q("_actions")); note != nullptr) {
    note->onNoteEdit(action, state, model);
  }
}

// A choice made in the panel, with what it changes.
void pick(const WingStructurePanel& panel, CommandState& state, const QString& id, const char* value) {
  const PartsModel model;
  state.setChoice(id, q(value));
  const QVector<InputDef> inputs = panel.inputs();
  if (const InputDef* input = inputOf(inputs, id); input != nullptr && input->onChange) {
    input->onChange(state, model);
  }
}

// A row added to a list inside an entry, as its button does.
void addRow(const WingStructurePanel& panel, CommandState& state, const QString& list) {
  const QVector<InputDef> inputs = panel.inputs();
  if (const InputDef* input = inputOf(inputs, list); input != nullptr) {
    const int row = state.rows(list);
    state.setRows(list, row + 1);
    if (input->onRowAdded) {
      input->onRowAdded(state, row);
    }
  }
}

bool shown(const WingStructurePanel& panel, const CommandState& state, const QString& id) {
  const QVector<InputDef> inputs = panel.inputs();
  const InputDef* input = inputOf(inputs, id);
  return input != nullptr && (!input->visible || input->visible(state));
}

QStringList values(const WingStructurePanel& panel, const CommandState& state, const QString& id) {
  QStringList all;
  const QVector<InputDef> inputs = panel.inputs();
  if (const InputDef* input = inputOf(inputs, id); input != nullptr) {
    for (const auto& option : input->choicesIn(state)) {
      all << option.first;
    }
  }
  return all;
}

QJsonArray strings(std::initializer_list<const char*> texts) {
  QJsonArray array;
  for (const char* text : texts) {
    array.append(q(text));
  }
  return array;
}

QJsonObject with(QJsonObject object, const QJsonObject& more) {
  for (auto it = more.begin(); it != more.end(); ++it) {
    object.insert(it.key(), it.value());
  }
  return object;
}

QJsonObject typed(const char* type, const QJsonObject& more = {}) { return with(more, {{q("type"), q(type)}}); }

QJsonObject place(const char* panel, const char* by, const char* at) {
  return {{q("panel"), q(panel)}, {q(by), q(at)}};
}

QJsonObject profileOf(const char* sketch) { return {{q("sketch"), q(sketch)}, {q("region"), q("R{c1,c2}")}}; }

// Every field of the five lists, of a rib group's grain and of a single
// rib's own openings.
QJsonObject fullDefinition() {
  const QJsonObject group{{q("id"), q("r1")},
                          {q("distribution"), typed("count", {{q("count"), q("5")}})},
                          {q("thickness"), q("2 mm")},
                          {q("grain"), q("diagonal")}};
  const QJsonArray limits{
      QJsonObject{{q("lightening"), q("l1")}, {q("edge_width"), q("9 mm")}, {q("maximum_height"), q("7 mm")}},
      QJsonObject{{q("lightening"), q("l2")}, {q("web_width"), q("8 mm")}, {q("maximum_width"), q("6 mm")}}};
  const QJsonObject own{{q("rib"), q("r1:root")}, {q("lightening"), limits}};
  const QJsonObject spar{{q("id"), q("s1")},
                         {q("section"), typed("rod", {{q("diameter"), q("8 mm")}})},
                         {q("start"), with(place("p1", "at_ratio", "0 %"), {{q("chord_ratio"), q("30 %")}})},
                         {q("end"), with(place("p2", "at_ratio", "100 %"), {{q("chord_ratio"), q("30 %")}})}};

  // Edge stock of each section.
  const QJsonObject fitted{{q("id"), q("e1")},
                           {q("name"), q("Nose")},
                           {q("side"), q("leading")},
                           {q("section"), typed("fitted", {{q("width"), q("12 mm")}, {q("end_width"), q("8 mm")}})},
                           {q("start"), place("p1", "at_ratio", "5 %")},
                           {q("end"), place("p2", "at_distance", "390 mm")},
                           {q("clearance"), q("0.1 mm")},
                           {q("machining_allowance"), q("1 mm")},
                           {q("material"), q("wood_balsa")},
                           {q("grain"), q("span")}};
  const auto bar = [](const char* id, const char* side, const QJsonObject& section) {
    return QJsonObject{{q("id"), q(id)},
                       {q("side"), q(side)},
                       {q("section"), section},
                       {q("start"), place("p1", "at_ratio", "0 %")},
                       {q("end"), place("p2", "at_ratio", "100 %")}};
  };
  const QJsonArray edges{fitted, bar("e2", "trailing", typed("triangular", {{q("width"), q("20 mm")}})),
                         bar("e3", "leading", typed("rectangle", {{q("width"), q("5 mm")}, {q("height"), q("6 mm")}})),
                         bar("e5", "leading", typed("round", {{q("diameter"), q("4 mm")}})),
                         bar("e6", "leading", typed("sketch", {{q("profile"), profileOf("F3")}}))};

  // Sheeting between two kinds of limits and a hollow shell.
  const QJsonObject sheet{{q("id"), q("k1")},
                          {q("name"), q("D Box")},
                          {q("sides"), q("upper")},
                          {q("panels"), strings({"p1"})},
                          {q("start"), QJsonObject{{q("ratio"), q("10 %")}}},
                          {q("end"), QJsonObject{{q("spar"), q("s1")}}},
                          {q("thickness"), q("1.5 mm")},
                          {q("material"), q("wood_balsa")},
                          {q("grain"), q("chord")}};
  const QJsonObject both{{q("id"), q("k2")},
                         {q("form"), q("sheet")},
                         {q("sides"), q("both")},
                         {q("end"), QJsonObject{{q("distance"), q("60 mm")}}},
                         {q("thickness"), q("1 mm")},
                         {q("lower_thickness"), q("0.8 mm")}};
  const QJsonObject shell{{q("id"), q("k3")},
                          {q("form"), q("shell")},
                          {q("thickness"), q("0.8 mm")},
                          {q("root_wall"), q("2 mm")},
                          {q("tip_wall"), q("1.6 mm")}};

  const QJsonArray kept{QJsonObject{{q("id"), q("x2")}, {q("start_ratio"), q("40 %")}, {q("end_ratio"), q("45 %")}}};
  const QJsonObject round{{q("id"), q("l1")},
                          {q("name"), q("Holes")},
                          {q("ribs"), strings({"r1"})},
                          {q("exclude"), strings({"r1:tip"})},
                          {q("shape"), typed("round")},
                          {q("chord_start_ratio"), q("10 %")},
                          {q("chord_end_ratio"), q("80 %")},
                          {q("kept"), kept},
                          {q("edge_width"), q("4 mm")},
                          {q("web_width"), q("3 mm")},
                          {q("maximum_width"), q("40 mm")},
                          {q("maximum_height"), q("15 mm")},
                          {q("minimum_size"), q("6 mm")}};
  const auto openings = [](const char* id, const QJsonObject& shape) {
    return QJsonObject{
        {q("id"), q(id)}, {q("shape"), shape}, {q("edge_width"), q("5 mm")}, {q("web_width"), q("5 mm")}};
  };
  const QJsonArray lightening{round, openings("l2", typed("outline", {{q("corner_radius"), q("2 mm")}})),
                              openings("l3", typed("rounded_rectangle", {{q("corner_radius"), q("1 mm")}})),
                              openings("l4", typed("ellipse")),
                              openings("l5", typed("sketch", {{q("profile"), profileOf("F4")}}))};

  const QJsonArray pins{QJsonObject{{q("id"), q("x1")},
                                    {q("chord_ratio"), q("70 %")},
                                    {q("diameter"), q("3 mm")},
                                    {q("depth"), q("10 mm")},
                                    {q("clearance"), q("0.1 mm")}},
                        QJsonObject{{q("id"), q("x3")},
                                    {q("chord_distance"), q("20 mm")},
                                    {q("diameter"), q("4 mm")},
                                    {q("depth"), q("12 mm")}}};
  const QJsonObject angled{{q("id"), q("j1")},
                           {q("name"), q("Blade")},
                           {q("at"), q("p1")},
                           {q("form"), q("angled")},
                           {q("section"), typed("rectangle", {{q("width"), q("10 mm")}, {q("height"), q("6 mm")}})},
                           {q("chord_ratio"), q("30 %")},
                           {q("vertical"), QJsonObject{{q("reference"), q("chord")}, {q("offset"), q("-1 mm")}}},
                           {q("inner_depth"), q("50 mm")},
                           {q("outer_depth"), q("40 mm")},
                           {q("minimum_depth"), q("30 mm")},
                           {q("clearance"), q("0.2 mm")},
                           {q("sleeve_wall"), q("1 mm")},
                           {q("pins"), pins},
                           {q("material"), q("steel")},
                           {q("sleeve_material"), q("aluminium_6061")},
                           {q("pin_material"), q("steel")}};
  const QJsonObject tube{{q("id"), q("j2")},
                         {q("at"), q("root")},
                         {q("section"), typed("tube", {{q("diameter"), q("8 mm")}, {q("wall"), q("1 mm")}})},
                         {q("chord_distance"), q("90 mm")},
                         {q("inner_depth"), q("60 mm")},
                         {q("outer_depth"), q("60 mm")}};

  const QJsonObject hinges{{q("count"), q("4")},        {q("width"), q("12 mm")},
                           {q("leaf"), q("9 mm")},      {q("thickness"), q("0.4 mm")},
                           {q("pin_diameter"), q("1 mm")}, {q("clearance"), q("0.1 mm")}};
  const QJsonObject aileron{{q("id"), q("c1")},
                            {q("name"), q("Outer Aileron")},
                            {q("kind"), q("aileron")},
                            {q("start"), place("p2", "at_ratio", "20 %")},
                            {q("end"), place("p2", "at_distance", "380 mm")},
                            {q("hinge_ratio"), q("75 %")},
                            {q("hinge_end_ratio"), q("70 %")},
                            {q("height"), q("upper")},
                            {q("gap"), q("0.5 mm")},
                            {q("end_clearance"), q("0.3 mm")},
                            {q("bevel_angle"), q("25 deg")},
                            {q("neutral_angle"), q("2 deg")},
                            {q("up_angle"), q("18 deg")},
                            {q("down_angle"), q("12 deg")},
                            {q("hinges"), hinges},
                            {q("material"), q("wood_balsa")},
                            {q("hinge_material"), q("steel")}};
  const QJsonObject flap{{q("id"), q("c4")},
                         {q("kind"), q("flap")},
                         {q("start"), place("p1", "at_ratio", "10 %")},
                         {q("end"), place("p1", "at_ratio", "90 %")},
                         {q("hinge_ratio"), q("72 %")},
                         {q("gap"), q("1 mm")}};
  return {{q("ribs"), QJsonArray{group}},
          {q("overrides"), QJsonArray{own}},
          {q("spars"), QJsonArray{spar}},
          {q("edges"), edges},
          {q("skins"), QJsonArray{sheet, both, shell}},
          {q("lightening"), lightening},
          {q("joints"), QJsonArray{angled, tube}},
          {q("controls"), QJsonArray{aileron, flap}}};
}

// OK without a change writes back what was stored, whichever entries are
// shown; an entry that is gone has its number no more.
void roundTripTests() {
  const QJsonObject def = fullDefinition();
  const WingStructurePanel panel;
  const PartsModel model;
  CommandState state = started(panel);
  panel.load(with(def, {{q("uid"), q("F2")}}), state, model, testPaths());
  const auto same = [&panel, &state, &def] {
    const QJsonObject again = built(panel, state);
    for (const QString& key : def.keys()) {
      const QJsonArray was = def.value(key).toArray();
      const QJsonArray now = again.value(key).toArray();
      for (int i = 0; i < was.size(); ++i) {
        if (now.at(i) != was.at(i)) {
          std::fprintf(stderr, "wing_structure_parts.cpp: %s %d is not as it was loaded\n", qPrintable(key), i);
          ++failures;
        }
      }
    }
    return again == def;
  };
  CHECK(same());
  CHECK(state.text(kEdgePrefix + kPartName) == q("Nose"));
  for (const auto& rows : panel.rows()) {
    rows->choose(state, rows->count(state) - 1);
  }
  CHECK(same());

  // New ones take the next number; a kept part and a pin a free one.
  act(panel, state, kEdges, 0);
  CHECK(state.text(kEdgePrefix + kPartId) == q("e7"));
  act(panel, state, kEdges, 2);
  act(panel, state, kEdges, 0);
  CHECK(state.text(kEdgePrefix + kPartId) == q("e8"));
  act(panel, state, kControls, 1);
  CHECK(state.text(kControlPrefix + kPartId) == q("c5") && state.choice(kControlKind) == q("flap"));
  panel.parts().rows(kJoints)->choose(state, 0);
  addRow(panel, state, kJointPins);
  CHECK(state.row(kJointPins, 2).text(kPlaceId) == q("x2"));
  panel.parts().rows(kLightening)->choose(state, 0);
  addRow(panel, state, kLightKept);
  CHECK(state.row(kLightKept, 1).text(kPlaceId) == q("x3"));

  // A zero that says nothing more is left out, one that is a parameter of the
  // feature's own stays.
  const QJsonObject flap = with(entry(def, "controls", 1), {{q("end_clearance"), q("d7")}, {q("up_angle"), q("20 deg")}});
  panel.load({{q("uid"), q("F2")}, {q("controls"), QJsonArray{flap}}}, state, model, testPaths());
  CHECK(state.parameterName(kControlPrefix + q("end_clearance")) == q("d7") && state.text(kMarked) == q("part:c4"));
  const QJsonObject again = entry(built(panel, state), "controls", 0);
  CHECK(again.contains(q("end_clearance")) && !again.contains(q("up_angle")));
}

// What the buttons add needs nothing more than OK, and nothing is said of a
// structure without such parts.
void newEntryTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  CHECK(built(panel, state).keys() == QStringList({q("ribs")}));
  CHECK(!panel.parts().makesBody(state));
  CHECK(!values(panel, state, kView).contains(q("no_skins")));
  for (const QString& list : WingStructureParts::lists()) {
    act(panel, state, list, 0);
    CHECK(state.text(kMarked) == q("part:") + state.text(WingStructureParts::idKey(list)));
  }
  CHECK(values(panel, state, kView).contains(q("no_skins")));
  const QJsonObject def = built(panel, state);
  CHECK(entry(def, "edges", 0) ==
        QJsonObject({{q("id"), q("e1")},
                     {q("side"), q("leading")},
                     {q("section"), typed("fitted", {{q("width"), q("10 mm")}})},
                     {q("start"), place("p1", "at_ratio", "0 %")},
                     {q("end"), place("p2", "at_ratio", "100 %")}}));
  CHECK(entry(def, "skins", 0) == QJsonObject({{q("id"), q("k1")}, {q("thickness"), q("1.5 mm")}}));
  CHECK(entry(def, "lightening", 0) == QJsonObject({{q("id"), q("l1")},
                                                    {q("shape"), typed("round")},
                                                    {q("edge_width"), q("5 mm")},
                                                    {q("web_width"), q("5 mm")}}));
  CHECK(entry(def, "joints", 0).value(q("at")) == q("p1"));
  CHECK(entry(def, "controls", 0).value(q("start")) == place("p2", "at_ratio", "20 %"));

  // The next edge stock is the other edge's; the next joint is at the root.
  act(panel, state, kEdges, 0);
  act(panel, state, kJoints, 0);
  CHECK(state.choice(kEdgePrefix + kSide) == q("trailing") && state.choice(kJointAt) == q("root"));
  CHECK(panel.parts().rows(kEdges)->nameOf(state, 1) == q("E2 (Trailing Edge)"));

  // A structure of a skin alone is one; openings without a rib are none.
  const WingStructurePanel skin;
  CommandState alone = started(skin);
  act(skin, alone, kRibs, 2);
  act(skin, alone, kLightening, 0);
  CHECK(skin.build(alone, testPaths()).asks);
  act(skin, alone, kSkins, 0);
  CHECK(built(skin, alone).contains(q("skins")));
}

// Only the inputs of the choices made are shown, and a choice that another
// one rules out goes.
void choiceTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  const QString section = kEdgePrefix + kPartType;
  CHECK(!shown(panel, state, section));
  act(panel, state, kEdges, 0);
  CHECK(shown(panel, state, section) && !values(panel, state, section).contains(q("triangular")));
  CHECK(shown(panel, state, kEdgePrefix + q("width")) && !shown(panel, state, kEdgePrefix + q("diameter")));
  pick(panel, state, kEdgePrefix + kSide, "trailing");
  CHECK(values(panel, state, section).contains(q("triangular")));
  pick(panel, state, section, "triangular");
  pick(panel, state, kEdgePrefix + kSide, "leading");
  CHECK(state.choice(section) == q("fitted"));
  pick(panel, state, section, "sketch");
  CHECK(shown(panel, state, kEdgePrefix + kPartProfile) && !shown(panel, state, kEdgePrefix + q("width")));
  pick(panel, state, section, "fitted");

  // A shell has no limits on the chord, and both sides.
  act(panel, state, kSkins, 0);
  pick(panel, state, kSkinPrefix + q("sides"), "upper");
  pick(panel, state, kSkinPrefix + kPartEnd + kLimit, "ratio");
  CHECK(shown(panel, state, kSkinPrefix + kPartEnd + kPlaceRatio));
  const QJsonObject sheet = entry(built(panel, state), "skins", 0);
  CHECK(sheet.value(q("sides")) == q("upper") && sheet.value(q("end")) == QJsonObject({{q("ratio"), q("30 %")}}));
  pick(panel, state, kSkinPrefix + kForm, "shell");
  CHECK(!shown(panel, state, kSkinPrefix + kPartEnd + kLimit) && shown(panel, state, kSkinPrefix + q("tip_wall")));
  const QJsonObject shell = entry(built(panel, state), "skins", 0);
  CHECK(!shell.contains(q("end")) && !shell.contains(q("sides")));

  act(panel, state, kJoints, 0);
  CHECK(!shown(panel, state, kJointPrefix + q("wall")) && !shown(panel, state, kJointPrefix + q("sleeve_wall")));
  pick(panel, state, kJointPrefix + kPartType, "tube");
  state.setChecked(kJointSleeve, true);
  CHECK(shown(panel, state, kJointPrefix + q("wall")) && shown(panel, state, kJointPrefix + q("sleeve_wall")));
  act(panel, state, kControls, 0);
  CHECK(!shown(panel, state, kHingePrefix + q("count")));
  state.setChecked(kControlHinged, true);
  CHECK(shown(panel, state, kHingePrefix + q("count")));
}

// What an entry still needs is said with its name, and entries that referred
// to what is taken out do not any more.
void neededTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  const auto error = [&panel, &state] { return panel.build(state, testPaths()).error; };
  act(panel, state, kEdges, 0);
  state.setChoice(kEdgePrefix + kPartType, q("sketch"));
  CHECK(error() == q("Pick the sketch profile of E1 (Leading Edge)."));
  state.setItems(kEdgePrefix + kPartProfile, {SelectionItem{SelectKind::Profile, q("F9"), q("R{c1}"), q("plane")}});
  CHECK(error() == q("E1 (Leading Edge): Pick another one."));
  state.setItems(kEdgePrefix + kPartProfile, {SelectionItem{SelectKind::Profile, q("F3"), q("R{c1}"), q("plane")}});
  CHECK(error().isEmpty());

  // A skin at a spar takes the first one; without it, it asks for another.
  act(panel, state, kSpars, 0);
  act(panel, state, kSkins, 0);
  pick(panel, state, kSkinPrefix + kPartEnd + kLimit, "spar");
  CHECK(state.choice(kSkinPrefix + kPartEnd + kSpar) == q("s1") && error().isEmpty());
  act(panel, state, kSpars, 2);
  CHECK(error() == q("Choose the spar that K1 (Skin) ends at."));
  act(panel, state, kSkins, 2);

  // The openings of a group and of a single rib go with it.
  act(panel, state, kRibs, 0);
  act(panel, state, kLightening, 0);
  pick(panel, state, kLightRibsUse, "chosen");
  CHECK(state.rows(kLightRibs) == 1 && state.row(kLightRibs, 0).choice(kGroup) == q("r1"));
  addRow(panel, state, kLightRibs);
  CHECK(state.row(kLightRibs, 1).choice(kGroup) == q("r2"));
  act(panel, state, kRibs, 2);
  CHECK(state.rows(kLightRibs) == 1 && error().isEmpty());
  state.setRows(kLightRibs, 0);
  CHECK(error() == q("Choose at least one rib group for L1 (Openings)."));
  pick(panel, state, kLightRibsUse, "all");
  act(panel, state, kOverrides, 0);
  state.setChoice(kOwnRib, q("r1:root"));
  addRow(panel, state, kOwnOpenings);
  state.setText(CommandState::rowKey(kOwnOpenings, 0, q("edge_width")), q("8 mm"));
  CHECK(entry(built(panel, state), "overrides", 0).value(q("lightening")) ==
        QJsonArray({QJsonObject{{q("lightening"), q("l1")}, {q("edge_width"), q("8 mm")}}}));
  addRow(panel, state, kOwnOpenings);
  state.setChoice(CommandState::rowKey(kOwnOpenings, 1, kOpening), q("l1"));
  CHECK(error() == q("The single rib has two entries for the same openings. Remove one of them."));
  act(panel, state, kLightening, 2);
  CHECK(state.rows(kOwnOpenings) == 0 && !built(panel, state).contains(q("lightening")));
}

// One half's answer: a rib with an opening, a skin's upper sheet, edge stock
// in each panel, a joiner and an aileron with a hinge.
QJsonObject answer() {
  const auto square = [](double z) {
    return QJsonArray{QJsonArray{0, 0, z}, QJsonArray{10, 0, z}, QJsonArray{10, 10, z}, QJsonArray{0, 10, z}};
  };
  const auto member = [](qint64 body, const QJsonObject& more) { return with(more, {{q("body"), body}}); };
  const auto ends = [&square](double from, double to) {
    return QJsonObject{{q("outline"), QJsonArray{square(from), square(to)}}};
  };
  const QJsonObject rib{{q("key"), q("r1:root")},
                        {q("name"), q("Rib 1")},
                        {q("body"), 1000000},
                        {q("outline"), square(0)},
                        {q("lightening"), QJsonArray{QJsonObject{{q("id"), q("l1")}, {q("outline"), square(0)}}}}};
  const auto part = [](const char* id, const QJsonArray& members) {
    return QJsonObject{{q("id"), q(id)}, {q("members"), members}};
  };
  const QJsonArray edge{member(1100100100, ends(0, 600)), member(1100100200, ends(600, 1000))};
  const QJsonObject axis{{q("axis"), QJsonArray{QJsonArray{30, 5, 540}, QJsonArray{30, 5, 660}}}};
  const QJsonObject hinge{{q("hinge_line"), QJsonArray{QJsonArray{75, 5, 680}, QJsonArray{75, 5, 980}}}};
  return {{q("ribs"), QJsonArray{rib}},
          {q("spars"), QJsonArray()},
          {q("edges"), QJsonArray{part("e1", edge)}},
          {q("skins"), QJsonArray{part("k1", QJsonArray{member(1200100101, ends(0, 600))})}},
          {q("joints"), QJsonArray{part("j1", QJsonArray{member(1300100000, axis)})}},
          {q("controls"), QJsonArray{part("c1", QJsonArray{member(1400100200, with(ends(680, 980), hinge)),
                                                           member(1400100201, QJsonObject())})}}};
}

void bodyTests() {
  using Kind = WingStructureBody::Kind;
  const auto skin = WingStructureBody::of(1250300402);
  CHECK(skin && skin->kind == Kind::Skin && skin->mirrored && skin->part == 3 && skin->panel == 4 && skin->place == 2);
  const auto joint = WingStructureBody::of(1300200003);
  CHECK(joint && joint->kind == Kind::Joint && !joint->mirrored && joint->part == 2 && joint->panel == 0 &&
        joint->place == 3);
  const auto last = WingStructureBody::of(1499909999);
  CHECK(last && last->kind == Kind::Control && last->mirrored && last->part == 499 && last->panel == 99);
  CHECK(!WingStructureBody::of(1000000001) && !WingStructureBody::of(1500100000));
  CHECK(WingStructureParts::listOf(q("k3")) == kSkins && WingStructureParts::listOf(q("s1")).isEmpty());
}

// The views, the marks and the highlighted lines.
void viewTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  for (const QString& list : WingStructureParts::lists()) {
    act(panel, state, list, 0);
  }
  panel.shared().info = readWingStructureInfo(answer());
  using Bodies = QList<qint64>;
  const auto seen = [&panel, &state](const char* view) {
    state.setChoice(kView, q(view));
    Bodies bodies;
    for (const qint64 body : Bodies{1000000, 1100100100, 1100100200, 1200100101, 1300100000, 1400100200}) {
      if (panel.shows(state, body)) {
        bodies << body;
      }
    }
    return bodies;
  };
  CHECK(seen("structure").size() == 6 && seen("ribs") == Bodies({1000000}) && seen("spars").isEmpty());
  CHECK(seen("no_skins") == Bodies({1000000, 1100100100, 1100100200, 1300100000, 1400100200}));
  state.setChoice(kViewPanel, q("p1"));
  CHECK(seen("panel") == Bodies({1000000, 1100100100, 1200100101, 1300100000})); // a joiner is in both
  state.setChoice(kViewPanel, q("p2"));
  CHECK(seen("panel") == Bodies({1100100200, 1300100000, 1400100200}));

  // A mark on each, on what is shown only.
  state.setChoice(kView, q("structure"));
  const auto mark = [&panel, &state](const QString& list) {
    QStringList all;
    for (const EditedRows::Place& place : panel.places(state, list)) {
      all << QStringLiteral("%1 %2").arg(place.text).arg(qRound(place.at.Z()));
    }
    return all.join(QLatin1Char(','));
  };
  CHECK(mark(kEdges) == q("E1 300") && mark(kSkins) == q("K1 300") && mark(kLightening) == q("L1 0"));
  CHECK(mark(kJoints) == q("J1 600") && mark(kControls) == q("C1 830"));
  const auto lines = [&panel, &state](const char* what) {
    state.setText(kMarked, q(what));
    return panel.marked(state).size();
  };
  CHECK(lines("part:e1") == 4 && lines("part:j1") == 1 && lines("part:c1") == 3 && lines("part:l1") == 1);
  state.setChoice(kView, q("no_skins"));
  CHECK(lines("part:k1") == 0 && mark(kSkins).isEmpty());
}

// A refusal about an entry selects it once and names it; a finding about one
// highlights it.
void answerTests() {
  const WingStructurePanel panel;
  const PartsModel model;
  CommandState state = started(panel);
  act(panel, state, kEdges, 0);
  act(panel, state, kEdges, 0);
  const auto edges = panel.parts().rows(kEdges);
  const QJsonObject refused{{q("error"), q("the stock is too wide")}, {q("parts"), strings({"e1"})}};
  panel.tellInfo(state, refused, q("The stock is too wide."));
  CHECK(panel.shared().infoError == q("E1 (Leading Edge): The stock is too wide."));
  CHECK(edges->current(state) == 0 && state.text(kMarked) == q("part:e1"));
  edges->choose(state, 1);
  panel.tellInfo(state, refused, q("The stock is too wide."));
  CHECK(edges->current(state) == 1); // the user went on in another entry

  const auto finding = [](const char* kind, const QJsonObject& about) {
    return with(about, {{q("kind"), q(kind)}, {q("message"), q(kind)}});
  };
  const QJsonArray findings{finding("edge_conflict", {{q("parts"), strings({"e1"})}}),
                            finding("joiner_fit", {{q("spars"), strings({"s1"})}, {q("parts"), strings({"j1"})}}),
                            finding("control_travel", {{q("parts"), strings({"c1"})}})};
  panel.tellInfo(state, with(answer(), {{q("findings"), findings}}), QString());
  const WingStructureShared& shared = panel.shared();
  CHECK(shared.infoError.isEmpty() && shared.info.findings.at(1).parts == QStringList({q("j1")}));
  CHECK(shared.info.found.contains(1100100100) && shared.info.found.contains(1300100000));
  CHECK(!shared.info.found.contains(1200100101) && !shared.info.found.contains(1000000));
  const QVector<InputDef> inputs = panel.inputs();
  const InputDef* list = inputOf(inputs, kFindings);
  if (list == nullptr) {
    return;
  }
  const auto lines = list->choicesIn(state);
  CHECK(lines.size() == 3 && lines.at(1).second.startsWith(q("S1, J1: ")) && lines.at(2).second.startsWith(q("C1: ")));
  const auto point = [&](const char* line) {
    state.setChoice(kFindings, q(line));
    list->onChange(state, model);
    return state.text(kMarked);
  };
  CHECK(point("1") == q("part:e1") && point("2") == q("part:j1") && point("3") == q("part:c1"));
}

} // namespace

int wingStructurePartsTests() {
  failures = 0;
  roundTripTests();
  newEntryTests();
  choiceTests();
  neededTests();
  bodyTests();
  viewTests();
  answerTests();
  if (failures == 0) {
    std::printf("wing structure parts tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(wingStructurePartsTests);
