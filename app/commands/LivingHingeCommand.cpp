// SPDX-License-Identifier: MIT
// Living Hinge (mitcad#7214; reference/build.md, "Living Hinge",
// app/command-notes/living-hinge.md): staggered slits cut through a flat
// plate inside sketch profiles, so that the plate bends there. The plate
// stays flat and has the slits in it, where Kerf Bend bends a sheet part and
// slits its flat pattern. The preview's remarks (the panel's message and the
// log) count the slits and say where they close.
#include <QJsonArray>

#include <algorithm>
#include <limits>

#include "../framework/TextProfiles.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "ProfilePicks.hpp"

namespace mitcad::cmd {
namespace {

const QString kThroughAll = QStringLiteral("through_all");
const QString kSymmetric = QStringLiteral("symmetric");
const QString kRunOut = QStringLiteral("run_out");

const Choices kExtents = {{kThroughAll, QStringLiteral("Through All")},
                          {QStringLiteral("distance"), QStringLiteral("Distance")}};

// As Cell Grid's: into the face the sketch lies on, or with Flip along the
// sketch normal; or both ways.
const Choices kDirections = {{QStringLiteral("one_side"), QStringLiteral("One Side")},
                             {kSymmetric, QStringLiteral("Symmetric")}};

const Choices kEdgeSlits = {{kRunOut, QStringLiteral("Run Out")},
                            {QStringLiteral("shorten"), QStringLiteral("Shortened")},
                            {QStringLiteral("whole"), QStringLiteral("Whole")}};

// The angle the panel gave by itself (CommandState::object): `text` while it
// is the panel's, `kept` when the feature's own is shown.
const QString kSuggested = QStringLiteral("suggested");

bool throughAll(const CommandState& state) { return state.choice(QStringLiteral("extent")) == kThroughAll; }

bool symmetric(const CommandState& state) { return state.choice(QStringLiteral("direction")) == kSymmetric; }

QString directionOf(const CommandState& state) {
  if (symmetric(state)) {
    return kSymmetric;
  }
  return state.checked(QStringLiteral("flip")) ? QStringLiteral("positive") : QStringLiteral("negative");
}

// Whether the picked area is longer along the sketch's y axis than along x:
// the box of its regions (the `profiles` query's measures); none while
// nothing is picked.
std::optional<bool> longerUpward(const Selection& profiles, const CommandContext& context) {
  if (profiles.isEmpty()) {
    return std::nullopt;
  }
  QStringList regions;
  for (const SelectionItem& item : profiles) {
    regions << item.name;
  }
  const QJsonArray all = context
                             .query({{QStringLiteral("query"), QStringLiteral("profiles")},
                                     {QStringLiteral("sketch"), profiles.first().owner},
                                     {QStringLiteral("measures"), true},
                                     {QStringLiteral("texts"), true}})
                             .toArray();
  double low[2] = {std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity()};
  double high[2] = {-low[0], -low[1]};
  for (const QJsonValue& value : all) {
    const QJsonObject row = value.toObject();
    const QJsonArray box = row.value(QStringLiteral("box")).toArray();
    // A whole text stands for each of its letters (mitcad#7368).
    const QJsonArray texts = row.value(QStringLiteral("text_ink")).toArray();
    const bool picked = regions.contains(row.value(QStringLiteral("region")).toString()) ||
                        std::any_of(texts.begin(), texts.end(), [&](const QJsonValue& text) {
                          return regions.contains(textProfileItem(row.value(QStringLiteral("sketch")).toString(),
                                                                  text.toString()).name);
                        });
    if (box.size() != 2 || !picked) {
      continue;
    }
    for (int axis = 0; axis < 2; ++axis) {
      low[axis] = std::min(low[axis], box.at(0).toArray().at(axis).toDouble());
      high[axis] = std::max(high[axis], box.at(1).toArray().at(axis).toDouble());
    }
  }
  if (!(high[0] > low[0]) || !(high[1] > low[1])) {
    return std::nullopt;
  }
  // As long both ways: along x.
  return high[1] - low[1] > high[0] - low[0] + 1e-6;
}

// The slits run along the area's longer side, across which the plate then
// bends, until Angle is typed over.
void suggestAngle(CommandState& state, const CommandContext& context) {
  const QString angle = QStringLiteral("angle");
  const QJsonObject suggested = state.object(kSuggested);
  if (suggested.value(QStringLiteral("kept")).toBool()) {
    return;
  }
  const QString last = suggested.value(QStringLiteral("text")).toString(QStringLiteral("0 deg"));
  if (state.hasText(angle) && state.text(angle) != last) {
    return; // typed over
  }
  const std::optional<bool> upward = longerUpward(state.items(QStringLiteral("profiles")), context);
  if (!upward) {
    return;
  }
  const QString text = *upward ? QStringLiteral("90 deg") : QStringLiteral("0 deg");
  if (!state.hasText(angle) || state.text(angle) != text) {
    state.setText(angle, text);
    state.setExpression(angle, text);
    state.setValue(angle, std::numeric_limits<double>::quiet_NaN()); // evaluated again
  }
  state.setObject(kSuggested, QJsonObject{{QStringLiteral("text"), text}});
}

} // namespace

CommandDef livingHingeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.living_hinge");
  def.name = QObject::tr("Living Hinge");
  def.icon = QStringLiteral("living-hinge");
  def.tooltip = QObject::tr("Cuts staggered slits into a flat plate so that it bends there");
  def.keywords = {QStringLiteral("lattice hinge"), QStringLiteral("kerf"), QStringLiteral("flex"),
                  QStringLiteral("slit"),          QStringLiteral("bend"), QStringLiteral("laser")};
  def.featureType = QStringLiteral("living_hinge");
  // The slits only cut: their tool is drawn as a cut's, as Cell Grid's.
  def.cutPreview = true;
  const auto distance = [](const CommandState& s) { return !throughAll(s); };
  def.inputs = {
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"), SelectKind::Profile, 1, 0)
          .withTooltip(QObject::tr("The area that bends: profiles of one sketch; a loop inside one is kept clear"))
          .withWholeTexts() // mitcad#7368
          .withOnChange(suggestAngle),
      valueInput(QStringLiteral("slit_length"), QObject::tr("Slit Length"), ValueKind::Length, QStringLiteral("20 mm"))
          .withTooltip(QObject::tr("How long each slit is, from end to end"))
          .withStepMinimum(0.0, true),
      valueInput(QStringLiteral("gap"), QObject::tr("Slit Gap"), ValueKind::Length, QStringLiteral("3 mm"))
          .withTooltip(QObject::tr("The uncut material between two slits of a row"))
          .withStepMinimum(0.0, true),
      valueInput(QStringLiteral("pitch"), QObject::tr("Row Pitch"), ValueKind::Length, QStringLiteral("1.5 mm"))
          .withTooltip(QObject::tr("The distance between the centers of two rows of slits"))
          .withStepMinimum(0.0, true),
      valueInput(QStringLiteral("slit_width"), QObject::tr("Slit Width"), ValueKind::Length, QStringLiteral("0.2 mm"))
          .withTooltip(QObject::tr("How wide each slit is: the laser's kerf, or wider for a 3D print"))
          .withStepMinimum(0.0, true),
      choiceInput(QStringLiteral("extent"), QObject::tr("Extent"), kExtents, kThroughAll)
          .withTooltip(QObject::tr("Through All: through the plate. Distance: the slits cut as deep as Depth")),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("How deep the slits cut from the sketch plane; Symmetric: to each side"))
          .withStepMinimum(0.0, true)
          .withVisible(distance),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kDirections, QStringLiteral("one_side"))
          .withTooltip(QObject::tr("One Side: into the face the sketch lies on, or flipped. Symmetric: both sides"))
          .withVisible(distance),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Cut along the sketch normal instead of into the face"))
          .withVisible([](const CommandState& s) { return !throughAll(s) && !symmetric(s); }),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The slits' direction from the sketch's X axis; the plate bends across it")),
      selectionInput(QStringLiteral("anchor"), QObject::tr("Anchor"),
                     SelectKind::Point | SelectKind::Vertex | SelectKind::SketchPoint, 0, 1)
          .withTooltip(QObject::tr("A slit's middle sits here; none: the slits are centered on the area"))
          .withAccepts(isPointLike),
      choiceInput(QStringLiteral("edge_slits"), QObject::tr("Edge Slits"), kEdgeSlits, kRunOut)
          .withTooltip(QObject::tr("Slits at the plate's edge: cut out through it, shortened to stay inside, or left out")),
      valueInput(QStringLiteral("margin"), QObject::tr("Margin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The least material between a slit's end and the edges"))
          .withStepMinimum(0.0),
      selectionInput(QStringLiteral("targets"), QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("The bodies cut; none: every body the slits reach"))
          .withoutMeshes(),
  };
  def.init = [](CommandState& state, const CommandContext& model) {
    newestProfile(state, model);
    suggestAngle(state, model);
  };
  def.enabled = [&context] { return hasProfiles(context) && hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    if (oneSketch(profiles, result, QStringLiteral("profiles"), model).isEmpty()) {
      return result;
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("living_hinge")},
                  {QStringLiteral("profiles"), profileRefsOf(profiles, state, model)},
                  {QStringLiteral("slit_length"), state.expression(QStringLiteral("slit_length"))},
                  {QStringLiteral("gap"), state.expression(QStringLiteral("gap"))},
                  {QStringLiteral("pitch"), state.expression(QStringLiteral("pitch"))},
                  {QStringLiteral("slit_width"), state.expression(QStringLiteral("slit_width"))},
                  {QStringLiteral("edge_slits"), state.choice(QStringLiteral("edge_slits"))}};
    if (throughAll(state)) {
      result.def.insert(QStringLiteral("through_all"), true);
    } else {
      result.def.insert(QStringLiteral("depth"), state.expression(QStringLiteral("depth")));
      result.def.insert(QStringLiteral("direction"), directionOf(state));
    }
    if (nonZero(state, QStringLiteral("angle"))) {
      result.def.insert(QStringLiteral("angle"), state.expression(QStringLiteral("angle")));
    }
    if (nonZero(state, QStringLiteral("margin"))) {
      result.def.insert(QStringLiteral("margin"), state.expression(QStringLiteral("margin")));
    }
    const Selection& anchor = state.items(QStringLiteral("anchor"));
    if (!anchor.isEmpty()) {
      result.def.insert(QStringLiteral("anchor"), anchor.first().reference());
    }
    const Selection& targets = state.items(QStringLiteral("targets"));
    if (!targets.isEmpty()) {
      result.def.insert(QStringLiteral("targets"), bodyUids(targets));
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setObject(kSuggested, QJsonObject{{QStringLiteral("kept"), true}});
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    for (const QString& key :
         {QStringLiteral("slit_length"), QStringLiteral("gap"), QStringLiteral("pitch"), QStringLiteral("slit_width"),
          QStringLiteral("depth"), QStringLiteral("angle"), QStringLiteral("margin")}) {
      loadValue(state, key, feature.value(key), feature, context);
    }
    state.setChoice(QStringLiteral("extent"),
                    feature.value(kThroughAll).toBool(false) ? kThroughAll : QStringLiteral("distance"));
    const QString direction = feature.value(QStringLiteral("direction")).toString(QStringLiteral("negative"));
    state.setChoice(QStringLiteral("direction"), direction == kSymmetric ? kSymmetric : QStringLiteral("one_side"));
    state.setChecked(QStringLiteral("flip"), direction == QStringLiteral("positive"));
    state.setChoice(QStringLiteral("edge_slits"), feature.value(QStringLiteral("edge_slits")).toString(kRunOut));
    const SelectionItem anchor = itemOf(feature.value(QStringLiteral("anchor")), context);
    if (anchor.isValid()) {
      state.setItems(QStringLiteral("anchor"), {anchor});
    }
    state.setItems(QStringLiteral("targets"), bodiesOf(feature.value(QStringLiteral("targets")).toArray()));
  };

  // An anchor the panel cannot show would be dropped by OK (as Cell Grid's).
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonValue anchor = feature.value(QStringLiteral("anchor"));
    return anchor.isUndefined() || anchor.isNull() || isShowable(anchor, context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString extent = throughAll(state) ? QStringLiteral("through all")
                                             : QStringLiteral("depth %1 %2")
                                                   .arg(number(state.value(QStringLiteral("depth"))), directionOf(state));
    return QStringLiteral("Added living hinge (edge slits: %1) in %2 profile(s): slits %3 x %4, gap %5, pitch %6, %7")
        .arg(label(kEdgeSlits, state.choice(QStringLiteral("edge_slits"))).toLower())
        .arg(state.items(QStringLiteral("profiles")).size())
        .arg(number(state.value(QStringLiteral("slit_length"))), number(state.value(QStringLiteral("slit_width"))),
             number(state.value(QStringLiteral("gap"))), number(state.value(QStringLiteral("pitch"))), extent);
  };
  return def;
}

} // namespace mitcad::cmd
