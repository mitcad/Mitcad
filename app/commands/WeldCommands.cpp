// SPDX-License-Identifier: MIT
// Weld (mitcad#2644; reference/build.md and app/COMMANDS.md, "Weld"): the Build
// tab's weld between two parts in the 3D model, in the Connect group, by
// its Type: a fillet, a groove (its angle and root gap), spots or a stake
// weld. The first part's joint edges are those picked, or every edge of
// the joint when none are; a part of another component (a frame's member)
// is read where it was picked, through the definition's `links`, as
// Extrude's objects are. Values left at 0 are left out, so that the
// model's defaults apply.
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

#include <QCoreApplication>

namespace mitcad::cmd {
namespace {

const Choices kWeldTypes = {{QStringLiteral("fillet"), QStringLiteral("Fillet")},
                            {QStringLiteral("groove"), QStringLiteral("Groove")},
                            {QStringLiteral("spot"), QStringLiteral("Spot")},
                            {QStringLiteral("stake"), QStringLiteral("Stake")}};

const Choices kWeldSides = {{QStringLiteral("arrow"), QStringLiteral("Arrow Side")},
                            {QStringLiteral("other"), QStringLiteral("Other Side")},
                            {QStringLiteral("both"), QStringLiteral("Both Sides")}};

const Choices kWeldBeads = {{QStringLiteral("solid"), QStringLiteral("Solid")},
                            {QStringLiteral("cosmetic"), QStringLiteral("Cosmetic")}};

QString weldType(const CommandState& state) { return state.choice(QStringLiteral("type")); }

std::function<bool(const CommandState&)> typeIn(const QStringList& types) {
  return [types](const CommandState& state) { return types.contains(weldType(state)); };
}

// Intermittent welds: a fillet, groove or stake weld whose check is on.
bool intermittent(const CommandState& state) {
  return weldType(state) != QStringLiteral("spot") && state.checked(QStringLiteral("intermittent"));
}

// Where the active component is seen (empty for the root): parts picked
// in another occurrence are linked from there.
QString activePath(const CommandContext& context) {
  try {
    const QJsonObject components = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    const QString active = components.value(QStringLiteral("active")).toString(QStringLiteral("C0"));
    return active == QStringLiteral("C0") ? QString() : firstOccurrencePath(components, active);
  } catch (...) {
    return QString();
  }
}

} // namespace

CommandDef weldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.weld");
  def.name = QObject::tr("Weld");
  def.icon = QStringLiteral("weld");
  def.tooltip = QObject::tr("A fillet, groove, spot or stake weld between two parts, its bead in the model");
  def.keywords = {QStringLiteral("weld"),  QStringLiteral("weldment"), QStringLiteral("fillet weld"),
                  QStringLiteral("butt"),  QStringLiteral("groove"),   QStringLiteral("spot weld"),
                  QStringLiteral("stake"), QStringLiteral("bead"),     QStringLiteral("frame")};
  def.featureType = QStringLiteral("weld");
  const auto groove = typeIn({QStringLiteral("groove")});
  const auto spot = typeIn({QStringLiteral("spot")});
  const auto notSpot = [](const CommandState& s) { return weldType(s) != QStringLiteral("spot"); };
  const auto sided = typeIn({QStringLiteral("fillet"), QStringLiteral("groove")});
  def.inputs = {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"), kWeldTypes, QStringLiteral("fillet"))
          .withTooltip(QObject::tr("Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. "
                                   "Stake: through the other")),
      selectionInput(QStringLiteral("body"), QObject::tr("Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part whose edges are welded: a member's end, a plate's edge"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("other"), QObject::tr("Other Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part it is welded to"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("edges"), QObject::tr("Joint Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("The part's edges on the other part; none: every edge of the joint"))
          .withActiveAfterPreselection(), // after both parts selected before (mitcad#3168)
      valueInput(QStringLiteral("size"), QObject::tr("Size"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withLabel([](const CommandState& s) {
            const QString type = weldType(s);
            if (type == QStringLiteral("groove")) {
              return QObject::tr("Depth");
            }
            if (type == QStringLiteral("spot")) {
              return QObject::tr("Diameter");
            }
            if (type == QStringLiteral("stake")) {
              return QObject::tr("Width");
            }
            return QObject::tr("Leg");
          })
          .withTooltip(QObject::tr("A fillet's leg, a groove's depth, a spot's diameter or a stake weld's width")),
      valueInput(QStringLiteral("angle"), QObject::tr("Groove Angle"), ValueKind::Angle, QStringLiteral("60 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The preparation's included angle; 0 for a square groove"))
          .withVisible(groove),
      valueInput(QStringLiteral("root_gap"), QObject::tr("Root Gap"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far apart the parts are at the groove's root"))
          .withVisible(groove),
      checkInput(QStringLiteral("intermittent"), QObject::tr("Intermittent"), false)
          .withTooltip(QObject::tr("Welds of one length at a pitch along each joint edge"))
          .withVisible(notSpot),
      valueInput(QStringLiteral("length"), QObject::tr("Weld Length"), ValueKind::Length, QStringLiteral("50 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Each weld's length"))
          .withVisible(intermittent),
      valueInput(QStringLiteral("pitch"), QObject::tr("Pitch"), ValueKind::Length, QStringLiteral("100 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From one weld's middle to the next"))
          .withVisible(intermittent),
      valueInput(QStringLiteral("spot_pitch"), QObject::tr("Spot Pitch"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From one spot to the next; 0: four diameters"))
          .withVisible(spot),
      choiceInput(QStringLiteral("side"), QObject::tr("Side"), kWeldSides, QStringLiteral("arrow"))
          .withTooltip(QObject::tr("The picked edges, the edges across the part from them, or both"))
          .withVisible(sided),
      textInput(QStringLiteral("process"), QObject::tr("Process"))
          .withTooltip(QObject::tr("The welding process, such as 135 or 141, for the weld symbol's tail")),
      // A weld's bead, apart from the sheet-metal Bead (QObject) in the
      // catalogues (mitcad#4598).
      choiceInput(QStringLiteral("bead"), QCoreApplication::translate("WeldLabel", "Bead"), kWeldBeads,
                  QStringLiteral("solid"))
          .withTooltip(QObject::tr("A solid body, or the weld's runs drawn as curves")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const SelectionItem& body = state.items(QStringLiteral("body")).first();
    const SelectionItem& other = state.items(QStringLiteral("other")).first();
    if (other.owner == body.owner) {
      return Built::failure(QObject::tr("Weld the part to another part."), QStringLiteral("other"));
    }
    const QString type = weldType(state);
    QJsonObject d{{QStringLiteral("type"), QStringLiteral("weld")},
                  {QStringLiteral("kind"), type},
                  {QStringLiteral("body"), body.owner},
                  {QStringLiteral("other"), other.owner},
                  {QStringLiteral("size"), state.expression(QStringLiteral("size"))}};
    QJsonArray edges;
    for (const SelectionItem& edge : state.items(QStringLiteral("edges"))) {
      if (edge.owner != body.owner || edge.occurrence != body.occurrence) {
        return Built::failure(QObject::tr("Pick the joint edges on the first part."), QStringLiteral("edges"));
      }
      edges.append(edge.name);
    }
    if (!edges.isEmpty()) {
      d.insert(QStringLiteral("edges"), edges);
    }
    const auto value = [&](const char* key, const char* input) {
      d.insert(QString::fromLatin1(key), state.expression(QString::fromLatin1(input)));
    };
    if (type == QStringLiteral("groove")) {
      value("angle", "angle");
      if (nonZero(state, QStringLiteral("root_gap"))) {
        value("root_gap", "root_gap");
      }
    }
    if (intermittent(state)) {
      value("length", "length");
      value("pitch", "pitch");
    }
    if (type == QStringLiteral("spot") && nonZero(state, QStringLiteral("spot_pitch"))) {
      value("pitch", "spot_pitch");
    }
    const QString side = state.choice(QStringLiteral("side"));
    if ((type == QStringLiteral("fillet") || type == QStringLiteral("groove")) && !side.isEmpty() &&
        side != QStringLiteral("arrow")) {
      d.insert(QStringLiteral("side"), side);
    }
    const QString process = state.text(QStringLiteral("process")).trimmed();
    if (!process.isEmpty()) {
      d.insert(QStringLiteral("process"), process);
    }
    if (state.choice(QStringLiteral("bead")) == QStringLiteral("cosmetic")) {
      d.insert(QStringLiteral("bead"), QStringLiteral("cosmetic"));
    }
    // A part of another component (a frame's member) is read where it
    // was picked.
    QJsonObject links;
    const QString here = activePath(model);
    if (!addObjectLink(links, body, here) || !addObjectLink(links, other, here)) {
      return Built::failure(QObject::tr("Pick each part once."), QStringLiteral("other"));
    }
    if (!links.isEmpty()) {
      d.insert(QStringLiteral("links"), links);
    }
    result.def = d;
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString kind = feature.value(QStringLiteral("kind")).toString();
    state.setChoice(QStringLiteral("type"), kind);
    state.setChoice(QStringLiteral("side"), feature.value(QStringLiteral("side")).toString(QStringLiteral("arrow")));
    state.setChoice(QStringLiteral("bead"), feature.value(QStringLiteral("bead")).toString(QStringLiteral("solid")));
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    Selection body = bodiesOf({feature.value(QStringLiteral("body"))});
    Selection other = bodiesOf({feature.value(QStringLiteral("other"))});
    for (SelectionItem& item : body) {
      linkObject(item, links);
    }
    for (SelectionItem& item : other) {
      linkObject(item, links);
    }
    Selection edges;
    for (const QJsonValue& name : feature.value(QStringLiteral("edges")).toArray()) {
      SelectionItem edge = itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                              {QStringLiteral("edge"), name}},
                                  context);
      if (!body.isEmpty()) {
        edge.occurrence = body.first().occurrence;
      }
      edges.append(edge);
    }
    state.setItems(QStringLiteral("body"), body);
    state.setItems(QStringLiteral("other"), other);
    state.setItems(QStringLiteral("edges"), edges);
    for (const char* key : {"size", "angle", "root_gap", "length"}) {
      loadValue(state, QString::fromLatin1(key), feature.value(QLatin1String(key)), feature, context);
    }
    loadValue(state, kind == QStringLiteral("spot") ? QStringLiteral("spot_pitch") : QStringLiteral("pitch"),
              feature.value(QStringLiteral("pitch")), feature, context);
    state.setChecked(QStringLiteral("intermittent"), feature.contains(QStringLiteral("length")));
    state.setText(QStringLiteral("process"), feature.value(QStringLiteral("process")).toString());
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added weld (%1)").arg(label(kWeldTypes, weldType(state)));
  };
  return def;
}

} // namespace mitcad::cmd
