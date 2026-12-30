// SPDX-License-Identifier: MIT
// The Wing Structure panel (commands/WingStructureInputs.hpp, mitcad#7196) on
// a command state, with the model's answers given here: the definition made
// and loaded back, the ribs meant by a key after the spacing changed, the
// body numbers, the rows' actions, the views and the marks.
#include "UnitTests.hpp"
#include "commands/WingStructureInputs.hpp"
#include "framework/Command.hpp"
#include "framework/EditedRows.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_structure_inputs.cpp:%d: check failed: %s\n", line, expression);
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
using mitcad::Selection;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using namespace mitcad::cmd;
using namespace mitcad::cmd::wingstructure;
using Look = CommandDef::PreviewLook;
using Tone = CommandDef::PreviewTone;

QString q(const char* text) { return QString::fromUtf8(text); }

// A model with a parameter of the feature F2, one of the design, and a
// wing's root chord.
class StructureModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(q("query")).toString();
    if (name == q("evaluate")) {
      return QJsonObject{{q("expression"), query.value(q("expression"))}, {q("value"), 300.0}};
    }
    if (name == q("parameters")) {
      return QJsonArray{QJsonObject{{q("name"), q("d7")}, {q("owner"), q("F2")}, {q("expression"), q("0 mm")}},
                        QJsonObject{{q("name"), q("RibSpacing")}, {q("expression"), q("100 mm")}}};
    }
    throw std::runtime_error("not answered");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
};

// A path is the curve's sketch and the chain; "gone" is one that the panel
// cannot show.
WingStructurePaths testPaths() {
  WingStructurePaths paths;
  paths.store = [](const Selection& items, bool chain, Built&, const QString&) {
    return QJsonValue(QJsonObject{{q("sketch"), items.first().owner}, {q("chain"), chain}});
  };
  paths.load = [](const QJsonValue& path, bool* chain) -> std::optional<Selection> {
    const QJsonObject from = path.toObject();
    if (from.value(q("sketch")) == q("gone")) {
      return std::nullopt;
    }
    if (chain != nullptr) {
      *chain = from.value(q("chain")).toBool();
    }
    return Selection{SelectionItem{SelectKind::SketchCurve, from.value(q("sketch")).toString(), q("c1"), QString()}};
  };
  return paths;
}

QJsonObject built(const WingStructurePanel& panel, const CommandState& state) {
  const Built result = panel.build(state, testPaths());
  if (!result.error.isEmpty()) {
    std::fprintf(stderr, "wing_structure_inputs.cpp: %s\n", qPrintable(result.error));
    ++failures;
  }
  return result.def;
}

QJsonObject entry(const QJsonObject& def, const char* list, int index) {
  return def.value(q(list)).toArray().at(index).toObject();
}

WingSource wing(bool bothHalves = false) {
  WingSource source;
  source.uid = q("F1");
  source.panels = {{q("p1"), q("Inner")}, {q("p2"), q("Outer")}};
  source.bothHalves = bothHalves;
  source.rootChord = 300.0;
  return source;
}

CommandState blank(const WingStructurePanel& panel) {
  CommandDef def;
  def.inputs = panel.inputs();
  CommandState state = def.initialState();
  for (const auto& rows : panel.rows()) {
    rows->start(state);
  }
  return state;
}

// The panel as the command starts it for a new structure.
CommandState started(const WingStructurePanel& panel, bool bothHalves = false) {
  panel.shared().source = wing(bothHalves);
  CommandState state = blank(panel);
  panel.start(state);
  panel.setSpacing(state, q("75 mm"));
  return state;
}

// A button of a list's note.
void act(const WingStructurePanel& panel, CommandState& state, const char* note, int action) {
  const StructureModel model;
  for (const InputDef& input : panel.inputs()) {
    if (input.id == q(note)) {
      input.onNoteEdit(action, state, model);
      return;
    }
  }
  CHECK(false);
}

QJsonArray strings(std::initializer_list<const char*> texts) {
  QJsonArray array;
  for (const char* text : texts) {
    array.append(q(text));
  }
  return array;
}

// The model's answer for one half with the panels of 600 and 400 mm divided
// into `inner` and `outer` parts: outlines of 100 x 10 mm at the ribs'
// places, a spar in a piece for each panel and one in one body.
// `placed`: each inner rib with its stretch's ends and its share, too.
QJsonObject answer(int inner, int outer, bool placed = false) {
  QJsonArray ribs;
  const auto add = [&ribs, placed](const QString& key, int body, double z, const char* panel, int of) {
    QJsonObject rib{{q("key"), key},
                    {q("name"), QStringLiteral("Rib %1").arg(ribs.size() + 1)},
                    {q("body"), body},
                    {q("outline"), QJsonArray{QJsonArray{0, 0, z}, QJsonArray{100, 0, z}, QJsonArray{100, 10, z},
                                              QJsonArray{0, 10, z}}}};
    if (panel != nullptr) {
      rib.insert(q("panel"), q(panel));
    }
    if (of > 0) {
      rib.insert(q("of"), of);
      if (placed) {
        const bool first = q(panel) == q("p1");
        rib.insert(q("between"), first ? strings({"root", "p1"}) : strings({"p1", "p2"}));
        rib.insert(q("share"), first ? z / 600.0 : (z - 600.0) / 400.0);
      }
    }
    ribs.append(rib);
  };
  add(q("r1:root"), 1000000, 0.0, nullptr, 0);
  for (int i = 1; i < inner; ++i) {
    add(QStringLiteral("r1:p1.%1").arg(i), 1001000 + i, 600.0 * i / inner, "p1", inner);
  }
  add(q("r1:p1"), 1001000, 600.0, "p1", 0);
  for (int i = 1; i < outer; ++i) {
    add(QStringLiteral("r1:p2.%1").arg(i), 1002000 + i, 600.0 + 400.0 * i / outer, "p2", outer);
  }
  add(q("r1:tip"), 1000001, 1000.0, nullptr, 0);
  const auto member = [](int body, double from, double to) {
    return QJsonObject{{q("body"), body}, {q("axis"), QJsonArray{QJsonArray{90, 5, from}, QJsonArray{90, 5, to}}}};
  };
  const QJsonObject tube{{q("id"), q("s1")},
                         {q("name"), q("Tube")},
                         {q("members"), QJsonArray{member(1001, 0, 600), member(1002, 600, 1000)}}};
  const QJsonObject rear{
      {q("id"), q("s2")}, {q("name"), q("Rear Spar")}, {q("members"), QJsonArray{member(2000, 0, 500)}}};
  return {{q("ribs"), ribs}, {q("spars"), QJsonArray{tube, rear}}};
}

// A new structure: a rib group and nothing the definition does not need.
void firstTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  const QJsonObject spacing{{q("type"), q("max_spacing")}, {q("spacing"), q("75 mm")}};
  const QJsonObject group{{q("id"), q("r1")}, {q("distribution"), spacing}, {q("thickness"), q("2 mm")}};
  CHECK(built(panel, state) == QJsonObject({{q("ribs"), QJsonArray({group})}}));
  CHECK(panel.looks(state).name == q("Transparent Outer Shape"));
  CHECK(state.text(kMarked) == q("group:r1"));

  // Another wing's spacing goes to a group that has the one before only.
  panel.setSpacing(state, q("30 mm"));
  CHECK(state.text(kRibSpacing) == q("30 mm"));
  state.setText(kRibSpacing, q("41 mm"));
  panel.setSpacing(state, q("50 mm"));
  CHECK(state.text(kRibSpacing) == q("41 mm"));

  // One half of two is said; a choice made for another wing is not.
  const WingStructurePanel both;
  CommandState halves = started(both, true);
  CHECK(!built(both, halves).contains(q("sides")));
  halves.setChoice(kSides, q("mirrored"));
  CHECK(built(both, halves).value(q("sides")) == q("mirrored"));
  both.shared().source = wing(false);
  CHECK(!built(both, halves).contains(q("sides")));

  // Chosen panels need one, and something must be made.
  state.setChoice(kPanelsUse, kChosen);
  CHECK(!panel.build(state, testPaths()).error.isEmpty());
  state.setChoice(kPanelsUse, kAll);
  act(panel, state, "ribs_actions", 2);
  CHECK(panel.build(state, testPaths()).asks);
}

QJsonObject with(QJsonObject object, const QJsonObject& more) {
  for (auto it = more.begin(); it != more.end(); ++it) {
    object.insert(it.key(), it.value());
  }
  return object;
}

QJsonObject typed(const char* type, const QJsonObject& more = {}) { return with(more, {{q("type"), q(type)}}); }

QJsonObject sparEnd(const char* panel, const char* at, const char* place, const char* chord, const char* where) {
  return {{q("panel"), q(panel)}, {q(at), q(place)}, {q(chord), q(where)}};
}

// A definition with every field of docs/wings.md.
QJsonObject fullDefinition() {
  const QJsonObject shape{{q("chord_start_ratio"), q("10 %")},    {q("chord_end_ratio"), q("70 %")},
                          {q("leading_edge_setback"), q("3 mm")}, {q("trailing_edge_setback"), q("4 mm")},
                          {q("clearance"), q("0.2 mm")},          {q("upper_allowance"), q("1 mm")},
                          {q("lower_allowance"), q("0 mm")},      {q("mode"), q("conforming")}};
  const QJsonArray extra{QJsonObject{{q("id"), q("x1")}, {q("panel"), q("p1")}, {q("distance"), q("130 mm")}},
                         QJsonObject{{q("id"), q("x4")}, {q("panel"), q("p2")}, {q("ratio"), q("40 %")}}};
  const QJsonObject main{{q("id"), q("r1")},
                         {q("name"), q("Main")},
                         {q("panels"), strings({"p1"})},
                         {q("distribution"), typed("max_spacing", {{q("spacing"), q("RibSpacing")}})},
                         {q("root_rib"), false},
                         {q("doubled"), strings({"p1"})},
                         {q("double_gap"), q("0.5 mm")},
                         {q("start_offset"), q("5 mm")},
                         {q("end_offset"), q("6 mm")},
                         {q("exclude"), strings({"p1.3"})},
                         {q("extra"), extra},
                         {q("thickness"), q("2 mm")},
                         {q("material"), q("wood_balsa")},
                         {q("orientation"), typed("spar", {{q("spar"), q("s1")}})}};
  const QJsonObject counted{{q("id"), q("r2")},
                            {q("distribution"), typed("count", {{q("count"), q("7")}})},
                            {q("tip_rib"), false},
                            {q("boundary_ribs"), false},
                            {q("thickness"), q("3 mm")},
                            {q("orientation"), typed("angle", {{q("angle"), q("12 deg")}})}};
  const QJsonArray positions{QJsonObject{{q("id"), q("x2")}, {q("ratio"), q("25 %")}},
                             QJsonObject{{q("id"), q("x3")}, {q("distance"), q("410 mm")}}};
  const QJsonObject placed{{q("id"), q("r5")},
                           {q("distribution"), typed("positions", {{q("positions"), positions}})},
                           {q("thickness"), q("1 mm")}};
  // The last cutout is of a spar that is not there any more.
  const QJsonArray cutouts{typed("none", {{q("spar"), q("s1")}}),
                           QJsonObject{{q("spar"), q("s4")}, {q("clearance"), q("1 mm")}},
                           typed("hole", {{q("spar"), q("s9")}})};
  const QJsonObject own{
      {q("rib"), q("r1:p1.3")}, {q("of"), 6}, {q("orientation"), typed("root")}, {q("cutouts"), cutouts}};
  const QJsonObject tube{{q("id"), q("s1")},
                         {q("name"), q("Main Spar")},
                         {q("section"), typed("tube", {{q("diameter"), q("12 mm")}, {q("wall"), q("1 mm")}})},
                         {q("start"), sparEnd("p1", "at_ratio", "0 %", "chord_ratio", "30 %")},
                         {q("end"), sparEnd("p2", "at_distance", "390 mm", "chord_distance", "45 mm")},
                         {q("vertical"), QJsonObject{{q("reference"), q("chord")}, {q("offset"), q("-2 mm")}}},
                         {q("rotation_angle"), q("10 deg")},
                         {q("clearance"), q("0.15 mm")},
                         {q("cutout"), typed("slot_above")},
                         {q("material"), q("carbon_fiber")}};
  // A web's height says nothing, but it is stored.
  const QJsonObject web{{q("id"), q("s2")},
                        {q("section"), typed("web", {{q("thickness"), q("1 mm")}, {q("lower_margin"), q("2 mm")}})},
                        {q("start"), sparEnd("p1", "at_ratio", "0 %", "chord_ratio", "50 %")},
                        {q("end"), sparEnd("p2", "at_ratio", "100 %", "chord_ratio", "50 %")},
                        {q("vertical"), QJsonObject{{q("reference"), q("upper")}}},
                        {q("path"), typed("follow", {{q("follow_twist"), false}})}};
  const QJsonObject size{{q("width"), q("8 mm")}, {q("height"), q("10 mm")}, {q("wall"), q("1 mm")}};
  const QJsonObject curve{{q("sketch"), q("F3")}, {q("chain"), true}};
  const QJsonObject bent{{q("id"), q("s4")},
                         {q("section"), typed("rectangular_tube", size)},
                         {q("start"), sparEnd("p1", "at_ratio", "0 %", "chord_ratio", "65 %")},
                         {q("end"), sparEnd("p1", "at_ratio", "100 %", "chord_ratio", "65 %")},
                         {q("vertical"), QJsonObject{{q("reference"), q("middle")}}},
                         {q("path"), typed("custom", {{q("curves"), curve}})}};
  return {{q("panels"), strings({"p1", "p2"})},
          {q("sides"), q("both")},
          {q("source_use"), q("physical")},
          {q("skin"), QJsonObject{{q("upper_allowance"), q("1.5 mm")}, {q("lower_allowance"), q("1.4 mm")}}},
          {q("ribs"), QJsonArray{with(main, shape), counted, placed}},
          {q("overrides"), QJsonArray{QJsonObject{{q("rib"), q("r1:root")},
                                                  {q("of"), 6},
                                                  {q("thickness"), q("3 mm")},
                                                  {q("material"), q("plywood_birch")}},
                                      with(own, shape)}},
          {q("spars"), QJsonArray{tube, web, bent}},
          {q("minimum_material"), q("1 mm")},
          {q("output"), q("components")}};
}

// OK without a change writes back what was stored.
void roundTripTests() {
  const QJsonObject def = fullDefinition();
  const WingStructurePanel panel;
  const StructureModel model;
  panel.shared().source = wing(true);
  CommandState state = blank(panel);
  const QJsonObject stored = with(def, {{q("uid"), q("F2")}});
  CHECK(WingStructurePanel::showable(stored, testPaths()));
  panel.load(stored, state, model, testPaths());
  CHECK(state.text(kFeature) == q("F2") && state.text(kRibName) == q("Main"));
  CHECK(state.text(kSparName) == q("Main Spar") && state.choice(kOwnRib) == q("r1:root|6"));
  const QJsonObject again = built(panel, state);
  for (const QString& key : def.keys()) {
    if (again.value(key) != def.value(key)) {
      std::fprintf(stderr, "wing_structure_inputs.cpp: %s is not as it was loaded\n", qPrintable(key));
      ++failures;
    }
  }
  CHECK(again == def);
  // The same whichever rows are shown.
  for (const auto& rows : panel.rows()) {
    rows->choose(state, rows->count(state) - 1);
  }
  CHECK(built(panel, state) == def);

  // A new rib place has a number that none of the group had.
  CHECK(state.text(kRibId) == q("r5"));
  for (const InputDef& input : panel.inputs()) {
    if (input.id == kRibPositions) {
      state.setRows(kRibPositions, 3);
      input.onRowAdded(state, 2);
    }
  }
  CHECK(state.row(kRibPositions, 2).text(kPlaceId) == q("x4"));

  // Fields that say nothing more, on a wing of one half: a zero that is a
  // parameter stays, one that is none is left out.
  panel.shared().source = wing(false);
  const QJsonObject offset{{q("id"), q("r1")},
                           {q("distribution"), typed("count", {{q("count"), q("3")}})},
                           {q("start_offset"), q("d7")},
                           {q("end_offset"), q("0 mm")},
                           {q("thickness"), q("2 mm")}};
  const QJsonObject little{
      {q("uid"), q("F2")}, {q("sides"), q("first")}, {q("skin"), QJsonObject()}, {q("ribs"), QJsonArray{offset}}};
  panel.load(little, state, model, testPaths());
  CHECK(state.text(kRibStartOffset) == q("0 mm") && state.parameterName(kRibStartOffset) == q("d7"));
  const QJsonObject plain = built(panel, state);
  CHECK(plain.value(q("sides")) == q("first") && plain.contains(q("skin")));
  CHECK(entry(plain, "ribs", 0).contains(q("start_offset")) && !entry(plain, "ribs", 0).contains(q("end_offset")));

  // A path the panel cannot show.
  const QJsonObject lost{{q("path"), typed("custom", {{q("curves"), QJsonObject{{q("sketch"), q("gone")}}}})}};
  CHECK(!WingStructurePanel::showable({{q("spars"), QJsonArray{lost}}}, testPaths()));
}

// The rows' buttons: ids that are not given again, and what goes with a row.
void actionTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  panel.shared().info = readWingStructureInfo(answer(6, 4));
  act(panel, state, "ribs_actions", 1);
  CHECK(state.text(kRibId) == q("r2") && state.text(kRibSpacing) == q("75 mm"));
  act(panel, state, "ribs_actions", 2);
  act(panel, state, "ribs_actions", 0);
  CHECK(state.text(kRibId) == q("r3") && state.text(kMarked) == q("group:r3"));
  CHECK(markedRibGroup(state) == q("R3 (Rib)"));

  act(panel, state, "spars_actions", 0);
  CHECK(state.text(kSparId) == q("s1") && state.choice(kSparStart + kPanel) == q("p1"));
  CHECK(state.choice(kSparEnd + kPanel) == q("p2") && state.text(kSparEnd + kAtRatio) == q("100 %"));
  CHECK(state.text(kSparStart + kChordRatio) == q("30 %"));

  // The first rib without values of its own, or the highlighted one.
  act(panel, state, "overrides_actions", 0);
  CHECK(state.choice(kOwnRib) == q("r1:root") && state.text(kMarked) == q("rib:r1:root"));
  state.setText(kMarked, q("rib:r1:p1.3"));
  act(panel, state, "overrides_actions", 0);
  CHECK(state.choice(kOwnRib) == q("r1:p1.3|6"));
  state.setRows(kOwnCutouts, 1);
  state.setChoice(CommandState::rowKey(kOwnCutouts, 0, kSpar), q("s1"));
  state.setChoice(CommandState::rowKey(kOwnCutouts, 0, kCutout), q("none"));
  CHECK(entry(built(panel, state), "overrides", 1).value(q("cutouts")) ==
        QJsonArray({typed("none", {{q("spar"), q("s1")}})}));
  act(panel, state, "spars_actions", 2);
  CHECK(state.rows(kOwnCutouts) == 0 && state.rows(kSpars) == 0);

  // Two entries of one rib are told.
  act(panel, state, "overrides_actions", 0);
  state.setChoice(kOwnRib, q("r1:root"));
  CHECK(!panel.build(state, testPaths()).error.isEmpty());
  CHECK(panel.rows().at(1)->nameOf(state, 1) == q("Rib 4 (Inner)"));
  act(panel, state, "overrides_actions", 1);
  CHECK(panel.build(state, testPaths()).error.isEmpty() && state.rows(kOverrides) == 2);

  // A group's single ribs go with it; the other group stays, with its mark.
  const auto ribs = panel.rows().front();
  ribs->choose(state, 0);
  act(panel, state, "ribs_actions", 2);
  CHECK(state.rows(kOverrides) == 0 && ribs->count(state) == 1 && ribGroupMark(state) == q("R3"));
  CHECK(ribs->nameOf(state, 0) == q("R3 (Rib)")); // in the session's messages

  // A cap has no height and no rotation: what the fields had is not written.
  act(panel, state, "spars_actions", 0);
  CHECK(state.text(kSparId) == q("s2") && panel.rows().at(2)->nameOf(state, 0) == q("S2 (Spar)"));
  state.setText(kSparOffset, q("4 mm"));
  state.setText(kSparRotation, q("5 deg"));
  state.setChoice(kSparVertical, q("upper"));
  CHECK(entry(built(panel, state), "spars", 0).value(q("rotation_angle")) == q("5 deg"));
  state.setChoice(kSparType, q("upper_cap"));
  const QJsonObject cap = entry(built(panel, state), "spars", 0);
  CHECK(!cap.contains(q("vertical")) && !cap.contains(q("rotation_angle")));
  CHECK(cap.value(q("section")).toObject().keys() == QStringList({q("thickness"), q("type"), q("width")}));
}

// A key means the rib at the same share of its stretch; else there is none,
// and the panel gives its values to another or takes them out.
void ribTests() {
  const WingStructureInfo six = readWingStructureInfo(answer(6, 4));
  CHECK(six.ribs.size() == 11 && six.spars.size() == 2);
  CHECK(six.spars.front().bodies == QVector<qint64>({1001, 1002}) && six.spars.front().axes.size() == 2);
  const auto key = [](const WingStructureInfo::Rib* rib) { return rib == nullptr ? QString() : rib->key; };
  CHECK(key(six.rib({q("r1:p1.3"), 6})) == q("r1:p1.3") && six.rib({q("r1:p1.3"), 5}) == nullptr);
  CHECK(key(six.rib({q("r1:p1")})) == q("r1:p1") && six.rib({q("r1:x1")}) == nullptr);
  // With its place it is found among more ribs, between the same ends.
  const WingStructureInfo eight = readWingStructureInfo(answer(8, 4, true));
  const WingStructureInfo five = readWingStructureInfo(answer(5, 4, true));
  const WingRibRef middle{q("r1:p1.3"), 6, {q("root"), q("p1")}, 0.5};
  CHECK(key(eight.rib(middle)) == q("r1:p1.4")); // 3 of 6 is 4 of 8
  CHECK(five.rib(middle) == nullptr);            // and no whole rib of 5
  CHECK(eight.rib({q("r1:p1.3"), 8, {q("p3"), q("p1")}, 0.375}) == nullptr); // another stretch with as many
  CHECK(middle.choice() == q("r1:p1.3|6|root|p1|0.5") && WingRibRef{q("r1:root")}.choice() == q("r1:root"));
  const WingRibRef again = WingRibRef::fromChoice(WingRibRef{q("r1:p1.1"), 7, middle.between, 1.0 / 7.0}.choice());
  CHECK(again.of == 7 && again.between == middle.between && again.share == 1.0 / 7.0);

  const WingStructurePanel panel;
  CommandState state = started(panel);
  panel.shared().info = six;
  state.setText(kMarked, q("rib:r1:p1.3"));
  act(panel, state, "overrides_actions", 0);
  state.setText(kOwnPrefix + kThickness, q("4 mm"));
  QJsonObject lost = answer(5, 4);
  lost.insert(q("unresolved"), QJsonArray{QJsonObject{{q("rib"), q("r1:p1.3")},
                                                      {q("of"), 6},
                                                      {q("choices"), strings({"r1:p1.1", "r1:p1.2"})}}});
  const QJsonObject gone{{q("kind"), q("unresolved_override")}, {q("rib"), q("r1:p1.3")}};
  const QJsonObject thin{{q("kind"), q("little_material")}, {q("rib"), q("r1:p2.1")}, {q("spars"), strings({"s2"})}};
  lost.insert(q("findings"), QJsonArray{gone, thin});
  panel.shared().info = readWingStructureInfo(lost);
  CHECK(panel.shared().info.found == QSet<qint64>({1002001, 2000}));
  // Told by its place, not by a name that another rib has now.
  CHECK(panel.rows().at(1)->nameOf(state, 0) == q("Place 3 in Inner"));
  QStringList choices;
  for (const InputDef& input : panel.inputs()) {
    if (input.id == kOverrides) { // with the panel's warning icon
      CHECK(input.choicesFor(state).first().second == QString(QChar(0x26A0)) + q("Place 3 in Inner\tThickness"));
    }
    if (input.id == q("lost")) {
      CHECK(input.noteFor(state).notice.startsWith(q("The rib at place 3 inside Inner has values of its own, but")));
    }
    if (input.id == kFindings) {
      // What a finding is about comes first; a rib that is gone is not the
      // one that has its key now, and highlights nothing.
      const auto lines = input.choicesFor(state);
      CHECK(lines.size() == 2 && lines.first().second.startsWith(q("Place 3 in Inner: ")));
      CHECK(lines.last().second.startsWith(q("Rib 7, S2: ")));
      const StructureModel model;
      CommandState pointed = state;
      pointed.setChoice(kFindings, q("1"));
      input.onChange(pointed, model);
      CHECK(pointed.text(kMarked).isEmpty() && pointed.choice(kViewRib) == state.choice(kViewRib));
      pointed.setChoice(kFindings, q("2"));
      input.onChange(pointed, model);
      CHECK(pointed.text(kMarked) == q("rib:r1:p2.1") && pointed.choice(kViewRib) == q("r1:p2.1|4"));
    }
    if (input.id == kLostRib) {
      CHECK(input.visible && input.visible(state));
      for (const auto& option : input.choicesFor(state)) {
        choices << option.first;
      }
    }
  }
  CHECK(choices == QStringList({QString(), q("r1:p1.1|5"), q("r1:p1.2|5")}));
  CommandState given = state;
  panel.giveLost(given, q("r1:p1.2|5"));
  CHECK(entry(built(panel, given), "overrides", 0) ==
        QJsonObject({{q("rib"), q("r1:p1.2")}, {q("of"), 5}, {q("thickness"), q("4 mm")}}));
  panel.removeLost(state);
  CHECK(state.rows(kOverrides) == 0);
}

// Two entries are about one rib by what they mean now, not by their keys; a
// rib left out keeps its place as well.
void placeTests() {
  const auto placed = [](const char* rib, int of, double share, const QJsonObject& more = {}) {
    return with(more,
                {{q("rib"), q(rib)}, {q("of"), of}, {q("between"), strings({"root", "p1"})}, {q("share"), share}});
  };
  const QJsonObject thick{{q("thickness"), q("4 mm")}};
  const auto loaded = [&](const QJsonObject& second, const QJsonArray& exclude) {
    const WingStructurePanel panel;
    const StructureModel model;
    panel.shared().source = wing(false);
    panel.shared().info = readWingStructureInfo(answer(12, 4, true));
    CommandState state = blank(panel);
    const QJsonObject group{{q("id"), q("r1")},
                            {q("distribution"), typed("count", {{q("count"), q("13")}})},
                            {q("thickness"), q("2 mm")},
                            {q("exclude"), exclude}};
    panel.load({{q("uid"), q("F2")},
                {q("ribs"), QJsonArray{group}},
                {q("overrides"), QJsonArray{placed("r1:p1.3", 6, 0.5, thick), second}}},
               state, model, testPaths());
    return panel.build(state, testPaths());
  };
  const QJsonArray left{q("tip"), placed("p1.4", 6, 4.0 / 6.0)};
  const QJsonObject other = placed("r1:p1.3", 12, 0.25, thick);
  const Built two = loaded(other, left);
  CHECK(two.error.isEmpty());
  CHECK(entry(two.def, "overrides", 1) == other);
  CHECK(entry(two.def, "ribs", 0).value(q("exclude")) == left);
  CHECK(!loaded(placed("r1:p1.6", 12, 0.5, thick), left).error.isEmpty());
  // Two that are not there: one only when both say the same.
  CHECK(loaded(placed("r1:p1.1", 5, 0.2, thick), left).error.isEmpty());

  // The choice of one left out keeps its value and is told by its place now.
  const WingStructurePanel panel;
  CommandState state = started(panel);
  QJsonObject said = answer(12, 4, true);
  panel.shared().info = readWingStructureInfo(said);
  state.setRows(kRibExclude, 1);
  const auto offered = [&](const QString& value) {
    state.setChoice(CommandState::rowKey(kRibExclude, 0, kRib), value);
    for (const InputDef& input : panel.inputs()) {
      if (input.id != kRibExclude) {
        continue;
      }
      for (const auto& option : input.children.front().choicesFor(state.row(kRibExclude, 0))) {
        if (option.first == value) {
          return option.second;
        }
      }
    }
    return QString();
  };
  CHECK(offered(q("p1.3|6|root|p1|0.5")) == q("Place 6 in Inner"));
  const QJsonObject gone{{q("rib"), q("r1:p1.2")}, {q("of"), 7}, {q("choices"), QJsonArray()}, {q("excluded"), true}};
  said.insert(q("unresolved"), QJsonArray{gone});
  panel.shared().info = readWingStructureInfo(said);
  CHECK(offered(q("p1.2|7|root|p1|0.285")) == q("Place 2 in Inner, gone"));
}

// Without a preview nothing is left of the last check but the ribs' names,
// and an error about a spar names its row and selects it once.
void failureTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  panel.addSpar(state);
  state.setText(kSparName, q("Main"));
  panel.addSpar(state);
  QJsonObject said = answer(6, 4);
  const QJsonObject thin{{q("kind"), q("little_material")}, {q("rib"), q("r1:p1.2")}, {q("spars"), strings({"s1"})}};
  said.insert(q("findings"), QJsonArray{thin});
  panel.tellInfo(state, said, QString());
  const WingStructureShared& shared = panel.shared();
  CHECK(shared.infoError.isEmpty() && shared.info.findings.size() == 1 && shared.info.found.size() == 3);
  CHECK(!panel.places(state, kRibs).empty() && !panel.places(state, kSpars).empty());
  panel.addOverride(state);
  panel.tellInfo(state, QJsonObject(), q("The skin leaves nothing of a rib."));
  CHECK(shared.infoError == q("The skin leaves nothing of a rib.") && shared.info.findings.empty());
  CHECK(panel.places(state, kRibs).empty() && panel.places(state, kSpars).empty());
  CHECK(panel.places(state, kOverrides).empty() && shared.info.found.isEmpty());
  state.setText(kMarked, q("group:r1"));
  CHECK(panel.marked(state).empty() && panel.rows().at(1)->nameOf(state, 0) == q("Rib 1 (root)"));

  const auto spars = panel.rows().at(2);
  const QJsonObject wall{{q("error"), q("the wall does not fit")}, {q("spars"), strings({"s1"})}};
  panel.tellInfo(state, wall, q("The wall does not fit."));
  CHECK(shared.infoError == q("S1 (Main): The wall does not fit."));
  CHECK(spars->current(state) == 0 && state.text(kMarked) == q("spar:s1"));
  spars->choose(state, 1);
  panel.tellInfo(state, wall, q("The wall does not fit."));
  CHECK(spars->current(state) == 1); // the user went on in another row
  panel.tellInfo(state, said, QString());
  CHECK(shared.infoError.isEmpty() && shared.info.ribs.size() == 11 && !panel.places(state, kSpars).empty());
}

// Show Wing: the wing's own bodies that are not so already.
void showWingTests() {
  const auto body = [](const char* uid, bool visible) {
    return QJsonObject{{q("uid"), q(uid)}, {q("visible"), visible}};
  };
  const QJsonArray bodies{body("F1.b0", true), body("F1.b1", false), body("F10.b0", true), body("F2.b1001", true)};
  const QJsonArray hidden = WingStructurePanel::showWing(bodies, q("F1"), false);
  CHECK(hidden.size() == 1);
  const QJsonObject command{{q("cmd"), q("set_body_visible")}, {q("uid"), q("F1.b0")}, {q("visible"), false}};
  CHECK(hidden.first().toObject() == command);
  const QJsonArray shown = WingStructurePanel::showWing(bodies, q("F1"), true);
  CHECK(shown.size() == 1 && shown.first().toObject().value(q("uid")).toString() == q("F1.b1"));
  CHECK(WingStructurePanel::showWing(bodies, QString(), false).isEmpty());
}

void bodyTests() {
  using Kind = WingStructureBody::Kind;
  CHECK(wingStructureBodyNumber(q("F2.b1001003")) == std::optional<qint64>(1001003));
  CHECK(!wingStructureBodyNumber(q("F2")) && !wingStructureBodyNumber(q("F2.bx")));
  const auto rib = WingStructureBody::of(1001003);
  CHECK(rib && rib->kind == Kind::Rib && rib->group == 1 && rib->panel == 1 && rib->place == 3 && !rib->mirrored);
  // The group r12, the mirrored half, the outer one of a doubled third rib.
  const auto outer = WingStructureBody::of(12502403);
  CHECK(outer && outer->group == 12 && outer->mirrored && outer->panel == 2 && outer->place == 403);
  const auto spar = WingStructureBody::of(502001);
  CHECK(spar && spar->kind == Kind::Spar && spar->mirrored && spar->spar == 2 && spar->panel == 1);
  const auto joined = WingStructureBody::of(0);
  CHECK(joined && joined->kind == Kind::Joined && !WingStructureBody::of(-1));
  CHECK(WingStructurePanel::tone(q("F2.b1001")) == Tone::Part);
  CHECK(WingStructurePanel::tone(q("F2.b1001003")) == Tone::Plain);
}

void viewTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  panel.addSpar(state);
  panel.addSpar(state);
  // The second spar ends in the first panel.
  state.setChoice(kSparEnd + kPanel, q("p1"));
  QJsonObject said = answer(6, 4);
  const QJsonObject outside{{q("kind"), q("surface_exit")}, {q("rib"), q("r1:p1.2")}, {q("spars"), strings({"s1"})}};
  said.insert(q("findings"), QJsonArray{outside});
  panel.shared().info = readWingStructureInfo(said);
  using Bodies = QList<qint64>;
  const auto shown = [&panel, &state](const char* view) {
    state.setChoice(kView, q(view));
    Bodies bodies;
    for (const qint64 body : Bodies{1000000, 1000001, 1001000, 1001002, 1002001, 1001, 1002, 2000}) {
      if (panel.shows(state, body)) {
        bodies << body;
      }
    }
    return bodies;
  };
  CHECK(shown("all").size() == 8 && shown("structure").size() == 8 && shown("outer").isEmpty());
  CHECK(shown("ribs") == Bodies({1000000, 1000001, 1001000, 1001002, 1002001}));
  CHECK(shown("spars") == Bodies({1001, 1002, 2000}));
  CHECK(shown("interference") == Bodies({1001002, 1001, 1002}));
  // A panel has the ribs at both its ends.
  state.setChoice(kViewPanel, q("p1"));
  CHECK(shown("panel") == Bodies({1000000, 1001000, 1001002, 1001, 2000}));
  state.setChoice(kViewPanel, q("p2"));
  CHECK(shown("panel") == Bodies({1000001, 1001000, 1002001, 1002}));
  state.setChoice(kViewRib, q("r1:p1.2|6"));
  CHECK(shown("rib") == Bodies({1001002}));

  // The wing is drawn by the look also while the design hides it.
  panel.shared().wingBodies.emplace_back(q("F1.b0"), nullptr);
  CHECK(panel.looks(state).beside.size() == 1 && panel.looks(state).beside.front().uid == q("F1.b0"));
  // The wing beside them, another body as it is.
  const auto source = [&panel, &state](const char* view) {
    state.setChoice(kView, q(view));
    const CommandDef::PreviewLooks looks = panel.looks(state);
    CHECK(looks.of(q("F9.b0"), false) == Look::Shown);
    return looks.of(q("F1.b0"), false);
  };
  CHECK(source("all") == Look::Shown && source("outer") == Look::Shown);
  CHECK(source("transparent") == Look::SeeThrough && source("rib") == Look::SeeThrough);
  CHECK(source("structure") == Look::Hidden && source("ribs") == Look::Hidden);
  const CommandDef::PreviewLooks ribs = panel.looks(state);
  CHECK(ribs.name == q("Ribs Only") && ribs.of(q("F2.b1001"), true) == Look::Hidden);
}

// One mark for a group, a single rib and a spar, on what is shown.
void markTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  panel.shared().info = readWingStructureInfo(answer(6, 4));
  panel.shared().world.SetTranslation(gp_Vec(0.0, 0.0, 7.0));
  panel.addSpar(state);
  panel.addSpar(state);
  state.setText(kMarked, q("rib:r1:p1.2"));
  panel.addOverride(state);
  const auto marks = [&panel, &state](const QString& list) {
    QStringList texts;
    for (const EditedRows::Place& place : panel.places(state, list)) {
      texts << QStringLiteral("%1 %2 %3").arg(place.row).arg(place.text).arg(qRound(place.at.Z()));
      CHECK(std::abs(place.at.Y() - 5.0) < 1e-12);
    }
    return texts;
  };
  // A single rib by the number in its name; the group's mark is on the
  // middle of the ten others, the sixth: the one between the panels.
  CHECK(marks(kOverrides) == QStringList({q("0 3 207")}));
  CHECK(marks(kRibs) == QStringList({q("0 R1 607")}));
  // A spar's off the outer end of its last piece, that way on the screen.
  const auto lines = [&panel, &state] {
    QStringList texts;
    for (const EditedRows::Place& place : panel.places(state, kSpars)) {
      const gp_Dir away = place.away.value_or(gp_Dir(0.0, 1.0, 0.0));
      const char* way = std::abs(away.Z() - 1.0) < 1e-12 ? "on" : std::abs(away.X()) > 1.0 - 1e-12 ? "aside" : "?";
      texts << QStringLiteral("%1 %2 %3").arg(place.text, q(way)).arg(place.line);
    }
    return texts;
  };
  CHECK(marks(kSpars) == QStringList({q("0 S1 1007"), q("1 S2 507")}));
  CHECK(lines() == QStringList({q("S1 on 0"), q("S2 on 0")}));
  for (const EditedRows::Place& place : panel.places(state, kRibs)) {
    CHECK(!place.away);
  }
  // At the end of what is shown of it. The two ends, one behind the other
  // along the spars, are now 100 mm apart, less than a quarter of the
  // structure's diagonal (251 mm): the second line is longer.
  state.setChoice(kView, q("panel"));
  state.setChoice(kViewPanel, q("p1"));
  CHECK(marks(kSpars) == QStringList({q("0 S1 607"), q("1 S2 507")}));
  CHECK(lines() == QStringList({q("S1 on 0"), q("S2 on 1")}));
  state.setChoice(kView, q("all"));
  // As many with two hundred ribs.
  panel.shared().info = readWingStructureInfo(answer(120, 80));
  CHECK(marks(kRibs).size() == 1);
  panel.shared().info = readWingStructureInfo(answer(6, 4));
  state.setChoice(kView, q("spars"));
  CHECK(marks(kRibs).isEmpty() && marks(kOverrides).isEmpty() && marks(kSpars).size() == 2);
  state.setChoice(kView, q("ribs"));
  CHECK(marks(kSpars).isEmpty());
  // The mark stays with its spar when the one before goes.
  state.setChoice(kView, q("all"));
  panel.rows().at(2)->choose(state, 0);
  act(panel, state, "spars_actions", 2);
  CHECK(marks(kSpars) == QStringList({q("0 S2 507")}));

  // The highlighted lines: closed outlines, and the axis of every piece.
  state.setText(kMarked, q("group:r1"));
  const auto outlines = panel.marked(state);
  CHECK(outlines.size() == 11 && outlines.front().size() == 5);
  CHECK(!outlines.empty() && std::abs(outlines.front().front().Z() - 7.0) < 1e-12);
  state.setText(kMarked, q("spar:s1"));
  CHECK(panel.marked(state).size() == 2);
  state.setText(kMarked, q("rib:r1:p1.3|6"));
  CHECK(panel.marked(state).size() == 1);
  // Only of what is shown.
  state.setChoice(kView, q("spars"));
  CHECK(panel.marked(state).empty());
  state.setText(kMarked, q("spar:s1"));
  CHECK(panel.marked(state).size() == 2);
  state.setChoice(kView, q("panel"));
  CHECK(panel.marked(state).size() == 1);
  state.setText(kMarked, q("group:r1"));
  CHECK(panel.marked(state).size() == 7);
  state.setChoice(kView, q("all"));
  state.setText(kMarked, QString());
  CHECK(panel.marked(state).empty());

  // The width left goes to the name in each list, whatever is widest.
  for (const InputDef& input : panel.inputs()) {
    if (input.id == kSpars || input.id == kRibs || input.id == kOverrides) {
      CHECK(input.fittedRows && input.fittedText == (input.id == kOverrides ? 0 : 1));
    }
  }
}

// The dots of spars that end side by side at the tip: none on another.
void sparMarkTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  // Ends at the tip, across the chord: the second before the first, the third
  // before both, the fourth between, the fifth behind them all; the sixth
  // ends 400 mm further in.
  const std::vector<std::pair<double, double>> ends{{90, 1000}, {60, 1000}, {40, 1000},
                                                    {80, 1000}, {95, 1000}, {70, 600}};
  QJsonArray spars;
  for (std::size_t i = 0; i < ends.size(); ++i) {
    panel.addSpar(state);
    const double x = ends[i].first;
    const double z = ends[i].second;
    const int number = static_cast<int>(i) + 1;
    const auto piece = [number, x](int body, double to) {
      return QJsonObject{{q("body"), 1000 * number + body},
                         {q("axis"), QJsonArray{QJsonArray{x, 5, 0}, QJsonArray{x, 5, to}}}};
    };
    // The mirrored half's piece has no dot.
    QJsonObject mirrored = piece(500000, z / 2.0);
    mirrored.insert(q("mirrored"), true);
    spars.append(QJsonObject{{q("id"), QStringLiteral("s%1").arg(number)},
                             {q("members"), QJsonArray{piece(0, z), mirrored}}});
  }
  QJsonObject said = answer(6, 4);
  said.insert(q("spars"), spars);
  panel.shared().info = readWingStructureInfo(said);
  const std::vector<EditedRows::Place> places = panel.places(state, kSpars);
  CHECK(places.size() == ends.size());
  if (places.size() != ends.size()) {
    return;
  }
  struct Expected {
    double x;
    double z;
    int line;
  };
  // On past the end, or away from the others across the chord.
  const std::vector<Expected> expected{{0, 1, 0}, {-1, 0, 0}, {-1, 0, 1}, {0, 1, 1}, {1, 0, 0}, {0, 1, 0}};
  for (std::size_t i = 0; i < expected.size(); ++i) {
    const EditedRows::Place& place = places[i];
    CHECK(std::abs(place.at.X() - ends[i].first) < 1e-12 && std::abs(place.at.Z() - ends[i].second) < 1e-12);
    CHECK(place.away && std::abs(place.away->X() - expected[i].x) < 1e-12 &&
          std::abs(place.away->Z() - expected[i].z) < 1e-12);
    CHECK(place.line == expected[i].line);
  }
}

// A line of Findings highlights its member until its finding is gone, and
// stays with one that has another line now; then the selected row again.
void findingTests() {
  const WingStructurePanel panel;
  const StructureModel model;
  CommandState state = started(panel);
  const auto thin = [](const char* rib) {
    return QJsonObject{{q("kind"), q("little_material")}, {q("rib"), q(rib)}, {q("spars"), strings({"s1"})}};
  };
  const auto tell = [&](const QJsonArray& findings) {
    QJsonObject said = answer(6, 4);
    said.insert(q("findings"), findings);
    panel.tellInfo(state, said, QString());
  };
  const auto point = [&](const char* line) {
    state.setChoice(kFindings, q(line));
    for (const InputDef& input : panel.inputs()) {
      if (input.id == kFindings) {
        input.onChange(state, model);
      }
    }
  };
  tell({thin("r1:p1.1"), thin("r1:p1.2")});
  point("2");
  CHECK(state.text(kMarked) == q("rib:r1:p1.2") && panel.marked(state).size() == 1);
  tell({thin("r1:p1.2")});
  CHECK(state.text(kMarked) == q("rib:r1:p1.2") && state.choice(kFindings) == q("1"));
  tell({});
  CHECK(state.text(kMarked) == q("group:r1") && state.choice(kFindings).isEmpty());
  tell({thin("r1:p1.1")});
  point("1");
  panel.tellInfo(state, QJsonObject(), q("The skin leaves nothing of a rib."));
  CHECK(state.text(kMarked) == q("group:r1"));
  // A row chosen after it stays highlighted.
  tell({thin("r1:p1.1")});
  point("1");
  act(panel, state, "spars_actions", 0);
  tell({});
  CHECK(state.text(kMarked) == q("spar:s1") && state.choice(kFindings).isEmpty());
  // And one chosen before it is again, the rib of View as it was.
  tell({thin("r1:p1.1")});
  point("1");
  CHECK(state.text(kMarked) == q("rib:r1:p1.1"));
  const QString rib = state.choice(kViewRib);
  tell({});
  CHECK(state.text(kMarked) == q("spar:s1") && state.choice(kViewRib) == rib);
}

// A folded section hides all of its rows: the panel ends one at a list or at
// rows of columns that have no heading of their own.
void sectionTests() {
  const WingStructurePanel panel;
  CommandState state = started(panel);
  int lists = 0;
  for (const InputDef& input : panel.inputs()) {
    const bool columns = input.type == InputDef::Type::Choice && !input.choiceColumns.isEmpty();
    if (input.type == InputDef::Type::List || columns) {
      ++lists;
      if (input.heading.isEmpty()) {
        std::fprintf(stderr, "wing_structure_inputs.cpp: %s has no heading\n", qPrintable(input.id));
        ++failures;
      }
    }
  }
  // The ribs' and spars' own eleven; five tables and six lists in their
  // entries and in a single rib's for the other parts (mitcad#7785).
  CHECK(lists == 22);

  // The tables' cells, short enough for four columns.
  act(panel, state, "spars_actions", 0);
  const auto line = [&panel, &state](const QString& list) {
    for (const InputDef& input : panel.inputs()) {
      if (input.id == list) {
        return input.choicesFor(state).first().second;
      }
    }
    return QString();
  };
  CHECK(line(kRibs) == q("R1\tRib\t\xe2\x89\xa4 75 mm\t2 mm"));
  CHECK(line(kSpars) == q("S1\tSpar\tTube\t10 \xc3\x97 1 mm"));
  state.setChoice(kSparType, q("rectangle"));
  state.setText(kSparPrefix + q("width"), q("3 mm"));
  state.setText(kSparPrefix + q("height"), q("0.6 cm"));
  CHECK(line(kSpars) == q("S1\tSpar\tBar\t3 mm \xc3\x97 0.6 cm"));
}

void sourceTests() {
  const StructureModel model;
  const QJsonArray panels{QJsonObject{{q("id"), q("p1")}, {q("name"), q("Inner")}}, QJsonObject{{q("id"), q("p4")}}};
  const QJsonObject def{{q("root_chord"), q("300 mm")}, {q("symmetry"), q("both")}, {q("sections"), panels}};
  const WingSource sections = readWingSource({{q("uid"), q("F1")}, {q("component"), q("C2")}, {q("def"), def}}, model);
  CHECK(sections.uid == q("F1") && sections.component == q("C2") && sections.bothHalves);
  CHECK(std::abs(sections.rootChord - 300.0) < 1e-12);
  CHECK(sections.panels.size() == 2 && sections.panelName(q("p4")) == q("Panel 4"));
  // A wing with its old fields is one panel.
  const QJsonObject single{{q("span"), q("200 mm")}};
  const WingSource old = readWingSource({{q("uid"), q("F1")}, {q("def"), single}}, model);
  CHECK(old.panels.size() == 1 && old.panels.first().first == q("p1") && !old.bothHalves);
}

} // namespace

int wingStructureInputsTests() {
  failures = 0;
  firstTests();
  roundTripTests();
  actionTests();
  ribTests();
  placeTests();
  failureTests();
  showWingTests();
  bodyTests();
  viewTests();
  markTests();
  sparMarkTests();
  findingTests();
  sectionTests();
  sourceTests();
  if (failures == 0) {
    std::printf("wing structure inputs tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(wingStructureInputsTests);
