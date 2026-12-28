// SPDX-License-Identifier: MIT
// Weld (mitcad#2644; reference/build.md and app/COMMANDS.md, "Weld"): the Build
// tab's weld between two parts in the 3D model, in the Connect group, by
// its Type: a fillet (its two legs and penetration), a groove (its depth,
// two bevel angles and two root gaps), spots or a stake weld, with a figure of
// the weld's section and what follows from its sizes (WeldFigure.hpp,
// mitcad#6571, mitcad#6702). A groove also welds a seam of one part, picked as
// both parts (mitcad#6562). The first part's joint edges are those picked, or every
// edge of the joint when none are; a part of another component (a frame's
// member) is read where it was picked, through the definition's `links`,
// as Extrude's objects are; of two copies of one component, which are one
// body, the second through `other_link` (mitcad#7511). Values left at 0 are
// left out, so that the model's defaults apply.
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "WeldFigure.hpp"

#include <cmath>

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

// The corner a fillet lies in, degrees, as the last preview that was built
// told it (`weld_corner`); a right angle before the first.
const QString kCorner = QStringLiteral("corner");

double cornerOf(const CommandState& state) { return state.object(kCorner).value(kCorner).toDouble(90.0); }

// What follows from the sizes (mitcad#6571): a fillet's angles and throat,
// a groove's angle and openings; nothing for the other types.
InputNote referenceNote(const CommandState& state, const LengthFormat& units) {
  constexpr double kDegrees = 180.0 / 3.14159265358979323846;
  const auto value = [&state](const char* id) { return state.value(QString::fromLatin1(id)); };
  InputNote note;
  if (weldType(state) == QStringLiteral("fillet")) {
    note.table = filletReferenceTable(
        filletReference(value("size"), value("leg2"), value("penetration"), cornerOf(state)), units);
  } else if (weldType(state) == QStringLiteral("groove")) {
    note.table = grooveReferenceTable(grooveReference(value("size"), value("bevel1") * kDegrees,
                                                      value("bevel2") * kDegrees, value("root_gap1"),
                                                      value("root_gap2")),
                                      units);
  }
  return note;
}

// An edited weld's links' target ({"target": <path>}), for weldPath().
const QString kLinksTarget = QStringLiteral("weld_links_target");

// Where the weld's component is seen (empty for the root): parts picked in
// another occurrence are linked to there. An edited weld keeps the target
// its links had while that occurrence is in the design; else the active
// component where the view shows it (mitcad#6471).
QString weldPath(const CommandState& state, const CommandContext& context) {
  const QString kept = str(state.object(kLinksTarget), "target");
  if (!kept.isEmpty() && !occurrenceComponent(kept, context).isEmpty()) {
    return kept;
  }
  return seenOccurrence(activeComponentUid(context), context);
}

} // namespace

CommandDef weldCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.weld");
  def.name = QObject::tr("Weld");
  def.icon = QStringLiteral("weld");
  def.tooltip = QObject::tr("A fillet, groove, spot or stake weld between two parts or along one's own seam");
  def.keywords = {QStringLiteral("weld"),  QStringLiteral("weldment"), QStringLiteral("fillet weld"),
                  QStringLiteral("butt"),  QStringLiteral("groove"),   QStringLiteral("spot weld"),
                  QStringLiteral("stake"), QStringLiteral("bead"),     QStringLiteral("frame"),
                  QStringLiteral("seam")};
  def.featureType = QStringLiteral("weld");
  const auto fillet = typeIn({QStringLiteral("fillet")});
  const auto groove = typeIn({QStringLiteral("groove")});
  const auto spot = typeIn({QStringLiteral("spot")});
  const auto notSpot = [](const CommandState& s) { return weldType(s) != QStringLiteral("spot"); };
  const auto sided = typeIn({QStringLiteral("fillet"), QStringLiteral("groove")});
  def.inputs = {
      choiceInput(QStringLiteral("type"), QObject::tr("Type"), kWeldTypes, QStringLiteral("fillet"))
          .withTooltip(QObject::tr("Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. "
                                   "Stake: through the other")),
      // Which size each field sets (mitcad#6571), as the Type's section.
      noteInput(
          QStringLiteral("figure"),
          [](const CommandState& state) {
            InputNote note;
            note.figure = weldFigure(weldType(state));
            return note;
          },
          nullptr),
      selectionInput(QStringLiteral("body"), QObject::tr("Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part whose edges are welded: a member's end, a plate's edge"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("other"), QObject::tr("Other Part"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The part it is welded to. Groove: pick the same part to weld its own seam"))
          .withoutMeshes(),
      selectionInput(QStringLiteral("edges"), QObject::tr("Joint Edges"), SelectKind::Edge, 0, 0)
          .withTooltip(QObject::tr("The part's edges on the other part or along the seam; none: the joint's own"))
          .withActiveAfterPreselection(), // after both parts selected before (mitcad#3168)
      valueInput(QStringLiteral("size"), QObject::tr("Size"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withLabel([](const CommandState& s) {
            const QString type = weldType(s);
            if (type == QStringLiteral("groove")) {
              return QObject::tr("Depth s");
            }
            if (type == QStringLiteral("spot")) {
              return QObject::tr("Diameter");
            }
            if (type == QStringLiteral("stake")) {
              return QObject::tr("Width");
            }
            return QObject::tr("Leg z1");
          })
          .withTooltip(QObject::tr(
              "A fillet's leg up the part, a groove's depth, a spot's diameter or a stake weld's width")),
      valueInput(QStringLiteral("leg2"), QObject::tr("Leg z2"), ValueKind::Length, QStringLiteral("5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The fillet's leg along the other part"))
          .withVisible(fillet),
      valueInput(QStringLiteral("penetration"), QObject::tr("Penetration s"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the bead reaches under the part from the joint edge; a solid bead takes "
                                   "that out of the part"))
          .withVisible(fillet),
      // The play of a part slipped on another (mitcad#7429).
      valueInput(QStringLiteral("root_gap"), QObject::tr("Root Gap"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The widest even gap between the parts that the bead is laid across; 0: only where "
                                   "they touch"))
          .withVisible(fillet),
      valueInput(QStringLiteral("bevel1"), QObject::tr("Bevel Angle Beta1"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The part's side of the groove, from square to its surface; 0 for no bevel"))
          .withVisible(groove),
      valueInput(QStringLiteral("bevel2"), QObject::tr("Bevel Angle Beta2"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The other part's side of the groove, from square to its surface; 0 for no bevel"))
          .withVisible(groove),
      // The root's gap on each side of the joint (mitcad#6702).
      valueInput(QStringLiteral("root_gap1"), QObject::tr("Root Gap g1"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the joint to the groove's root in the part; a wider gap is filled too"))
          .withVisible(groove),
      valueInput(QStringLiteral("root_gap2"), QObject::tr("Root Gap g2"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(
              QObject::tr("From the joint to the groove's root in the other part; a wider gap is filled too"))
          .withVisible(groove),
      // What follows from the sizes, read only (mitcad#6571).
      noteInput(
          QStringLiteral("reference"),
          [&context](const CommandState& state) { return referenceNote(state, context.lengthFormat()); }, nullptr),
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
    const QString type = weldType(state);
    // A groove welds one part's own seam (mitcad#6562); two copies of a
    // component are two parts (mitcad#7511).
    const bool copies = other.owner == body.owner && other.occurrence != body.occurrence;
    if (other.owner == body.owner && !copies && type != QStringLiteral("groove")) {
      return Built::failure(QObject::tr("Weld the part to another part."), QStringLiteral("other"));
    }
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
    if (type == QStringLiteral("fillet")) {
      value("leg2", "leg2");
      if (nonZero(state, QStringLiteral("penetration"))) {
        value("penetration", "penetration");
      }
      if (nonZero(state, QStringLiteral("root_gap"))) {
        value("root_gap", "root_gap");
      }
    }
    if (type == QStringLiteral("groove")) {
      value("bevel1", "bevel1");
      value("bevel2", "bevel2");
      for (const char* gap : {"root_gap1", "root_gap2"}) {
        if (nonZero(state, QString::fromLatin1(gap))) {
          value(gap, gap);
        }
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
    const QString here = weldPath(state, model);
    addObjectLink(links, body, here);
    if (copies) {
      QJsonObject seen;
      if (!other.occurrence.isEmpty()) {
        seen.insert(QStringLiteral("source"), other.occurrence);
      }
      if (!here.isEmpty()) {
        seen.insert(QStringLiteral("target"), here);
      }
      d.insert(QStringLiteral("other_link"), seen);
    } else {
      addObjectLink(links, other, here);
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
    // Its own component's part where the links lead, so that it is written
    // without a link again whichever occurrence is shown now.
    const QJsonObject otherLink = feature.value(QStringLiteral("other_link")).toObject();
    const QString target = str(links.isEmpty() ? otherLink : links.constBegin().value().toObject(), "target");
    state.setObject(kLinksTarget, QJsonObject{{QStringLiteral("target"), target}});
    for (Selection* part : {&body, &other}) {
      for (SelectionItem& item : *part) {
        item.occurrence = target;
        linkObject(item, links);
      }
    }
    // The second part by a link of its own (mitcad#7511).
    if (feature.contains(QStringLiteral("other_link"))) {
      for (SelectionItem& item : other) {
        item.occurrence = str(otherLink, "source");
      }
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
    for (const char* key :
         {"size", "leg2", "penetration", "root_gap", "bevel1", "bevel2", "root_gap1", "root_gap2", "length"}) {
      loadValue(state, QString::fromLatin1(key), feature.value(QLatin1String(key)), feature, context);
    }
    // A weld saved with one leg or with the groove's included angle
    // (before mitcad#6571): both legs as long, half the angle each side.
    if (!feature.contains(QStringLiteral("leg2"))) {
      state.setText(QStringLiteral("leg2"), state.text(QStringLiteral("size")));
    }
    const auto halves = [&](const char* key, const char* first, const char* second) {
      const QJsonValue whole = feature.value(QLatin1String(key));
      if (!whole.isNull() && !whole.isUndefined()) {
        const QString half = halfOf(context.valueText(whole, feature.value(QStringLiteral("uid")).toString()));
        state.setText(QString::fromLatin1(first), half);
        state.setText(QString::fromLatin1(second), half);
      }
    };
    halves("angle", "bevel1", "bevel2");
    // One root gap (before mitcad#6702): half of it on each side.
    if (kind == QStringLiteral("groove")) {
      halves("root_gap", "root_gap1", "root_gap2");
    }
    loadValue(state, kind == QStringLiteral("spot") ? QStringLiteral("spot_pitch") : QStringLiteral("pitch"),
              feature.value(QStringLiteral("pitch")), feature, context);
    state.setChecked(QStringLiteral("intermittent"), feature.contains(QStringLiteral("length")));
    state.setText(QStringLiteral("process"), feature.value(QStringLiteral("process")).toString());
  };

  // The corner the previewed fillet lies in, for its reference values
  // (mitcad#6571): a changed one shows the rows again (the preview,
  // computed already, comes from the cache).
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonValue corner = report.value(QStringLiteral("weld_corner"));
    if (!corner.isDouble() || std::abs(corner.toDouble() - cornerOf(state)) < 0.01) {
      return false;
    }
    state.setObject(kCorner, QJsonObject{{kCorner, corner}});
    return true;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added weld (%1)").arg(label(kWeldTypes, weldType(state)));
  };
  return def;
}

} // namespace mitcad::cmd
