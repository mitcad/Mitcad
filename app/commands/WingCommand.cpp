// SPDX-License-Identifier: MIT
// Wing (mitcad#6185, mitcad#7196; docs/wings.md, reference/solid-features.md
// "Wing", app/COMMANDS.md "Wing"): Solid › Create after Pipe. A solid wing
// from airfoils, of one panel or of several sections, placed by a pick as
// the primitives are (PlaceInputs.hpp): the root's quarter chord lies there,
// its chord along the placement's x axis and the span along its normal. The
// rows of the shape are WingSections.hpp's; here are the placement, the
// handles, the lines round the selected section and the wing's spans. Every
// value goes into the definition, so that each is a parameter of the wing.
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <QJsonArray>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include "AirfoilInputs.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"
#include "WingSections.hpp"

namespace mitcad::cmd {
namespace {

PlacePanel wingPlace() {
  PlacePanel panel;
  panel.command = QObject::tr("Wing");
  // Which way the chord runs matters.
  panel.turns = [](const CommandState&) { return true; };
  return panel;
}

// The rows of the panel the handles read, which are made with the rows.
using SharedRows = std::shared_ptr<std::weak_ptr<const EditedRows>>;

// A chord's or the span's arrow with its value box: the selected section's
// span from its inner station along the normal, a chord from its quarter
// chord to its trailing edge, three quarters of it.
enum class Size { Span, RootChord, Chord };

WingHooks::Handle handle(const PlacePanel& place, const SharedRows& shared, Size size) {
  return [=](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
    const std::shared_ptr<const EditedRows> rows = shared->lock();
    const auto frame = placeFrame(state, model, place);
    const int section = rows ? rows->current(state) : -1;
    if (!frame || section < 0) {
      return std::nullopt;
    }
    const std::vector<WingStation> stations = wingStations(state, *rows);
    const int at = size == Size::RootChord ? 0 : size == Size::Chord ? section + 1 : section;
    const WingStation& station = stations.at(static_cast<std::size_t>(at));
    if (!std::isfinite(station.x) || !std::isfinite(station.y) || !std::isfinite(station.z)) {
      return std::nullopt;
    }
    // The mirrored half alone goes the other way.
    const double side = state.choice(QStringLiteral("symmetry")) == QLatin1String("mirrored") ? -1.0 : 1.0;
    gp_Pnt origin = frame->origin;
    origin.Translate(gp_Vec(frame->normal) * (side * station.z) + gp_Vec(frame->x) * station.x +
                     gp_Vec(frame->y) * station.y);
    const gp_Dir outwards = side < 0.0 ? frame->normal.Reversed() : frame->normal;
    Manipulator m = arrow(origin, size == Size::Span ? outwards : frame->x);
    m.factor = size == Size::Span ? 1.0 : 0.75;
    m.valueBox = true;
    m.boxAtTip = true;
    // Stepped by the shortest chord (mitcad#1431).
    for (const WingStation& each : stations) {
      if (std::isfinite(each.chord) && each.chord > 0.0 && (m.scale <= 0.0 || each.chord < m.scale)) {
        m.scale = each.chord;
      }
    }
    return m;
  };
}

// `wing_info`'s answer of an aligned tip.
const QString kTipAlignment = QStringLiteral("tip_alignment");

// What the model says of the wing the panel shows (`wing_info`): its spans
// and the lines round its panels, in its component's coordinates; empty
// while the rows do not make a wing.
QJsonObject wingInfo(const CommandState& state, const CommandContext& model, const PlacePanel& place,
                     const EditedRows& rows) {
  Built built;
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("wing")}};
  if (!addPlace(def, state, model, place, built) || !addWingShape(def, state, rows, built)) {
    return {};
  }
  addOperation(def, state);
  try {
    return model.queryObject({{QStringLiteral("query"), QStringLiteral("wing_info")}, {QStringLiteral("def"), def}});
  } catch (const std::exception&) {
    return {}; // the preview says what is wrong
  }
}

std::vector<gp_Pnt> lineOf(const QJsonArray& points) {
  std::vector<gp_Pnt> line;
  line.reserve(static_cast<std::size_t>(points.size()));
  for (const QJsonValue& value : points) {
    const QJsonArray at = value.toArray();
    if (at.size() == 3) {
      line.emplace_back(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble());
    }
  }
  return line;
}

} // namespace

CommandDef wingCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.wing");
  def.name = QObject::tr("Wing");
  def.icon = QStringLiteral("wing");
  def.featureType = QStringLiteral("wing");
  def.tooltip = QObject::tr("A solid wing of one or more panels between airfoils, with a wingtip");
  def.keywords = {QStringLiteral("airfoil"), QStringLiteral("aerofoil"), QStringLiteral("naca"),
                  QStringLiteral("fin"),     QStringLiteral("blade"),    QStringLiteral("aircraft"),
                  QStringLiteral("winglet"), QStringLiteral("wingtip")};
  const PlacePanel place = wingPlace();
  const SharedRows shared = std::make_shared<std::weak_ptr<const EditedRows>>();
  WingHooks hooks;
  hooks.span = handle(place, shared, Size::Span);
  hooks.rootChord = handle(place, shared, Size::RootChord);
  hooks.chord = handle(place, shared, Size::Chord);
  hooks.placement = [place](const CommandState& state, const CommandContext& model) {
    QJsonObject placed;
    Built unplaced;
    return addPlace(placed, state, model, place, unplaced) ? placed : QJsonObject();
  };
  // The curves picked and no others: two guides of one sketch can meet.
  hooks.path = [](const Selection& picked, Built& error, const QString& input, const CommandContext& model) {
    return pathOf(picked, false, error, input, model);
  };
  hooks.sectionPlaces = [place, shared](const CommandState& state, const CommandContext& model) {
    std::vector<EditedRows::Place> places;
    if (const std::shared_ptr<const EditedRows> sections = shared->lock()) {
      places = wingSectionPlaces(state, *sections, wingInfo(state, model, place, *sections));
    }
    // Where the picked occurrence is seen, as the handles (handlesSeenAt).
    if (const std::optional<gp_Trsf> seen = placeSeenAt(state, model); seen && !places.empty()) {
      for (EditedRows::Place& each : places) {
        each.at.Transform(*seen);
        if (each.away) {
          each.away->Transform(*seen);
        }
      }
    }
    return places;
  };
  const WingPanel panel = wingPanel(hooks);
  const std::shared_ptr<const EditedRows> rows = panel.rows;
  *shared = rows;
  def.editedRows = {rows};
  def.inputs = placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.inputs += panel.inputs;
  def.inputs += operationInputs();
  def.init = [place, rows](CommandState& state, const CommandContext& model) {
    initPlace(state, model, place);
    startWing(state, *rows);
  };

  def.build = [place, rows](const CommandState& state, const CommandContext& model) {
    Built result;
    result.def = {{QStringLiteral("type"), QStringLiteral("wing")}};
    if (!addPlace(result.def, state, model, place, result)) {
      return result;
    }
    QJsonObject made = result.def;
    if (!addWingShape(made, state, *rows, result)) {
      return result;
    }
    addOperation(made, state);
    result.def = made;
    return result;
  };

  def.load = [place, rows](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    loadPlace(feature, state, model, place);
    loadOperation(feature, state);
    loadWingShape(state, *rows, feature, model);
    const QJsonObject tip = feature.value(QStringLiteral("wingtip")).toObject();
    for (const WingGuide& guide : wingGuides()) {
      const QJsonValue path = tip.value(guide.field);
      state.setItems(guide.input, path.isObject() ? pathItems(path, model).value_or(Selection{}) : Selection{});
    }
  };

  // A profile the panel has no rows for keeps the wing out of it, as a
  // placement it cannot show does, and a guide curve that is no pick.
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonObject tip = feature.value(QStringLiteral("wingtip")).toObject();
    for (const WingGuide& guide : wingGuides()) {
      if (tip.contains(guide.field) && !pathItems(tip.value(guide.field), context)) {
        return false;
      }
    }
    return placeShowable(feature, context) && wingShapeShowable(feature);
  };

  // The selected section of several, round its panel and at its outer
  // station, and the line that an aligned tip ends on.
  def.viewLines = [place, rows](const CommandState& state,
                                const CommandContext& model) -> std::vector<std::vector<gp_Pnt>> {
    const bool aligned = wingTipAligned(state);
    if (rows->count(state) < 2 && !aligned) {
      return {};
    }
    std::vector<std::vector<gp_Pnt>> lines;
    const QJsonObject info = wingInfo(state, model, place, *rows);
    if (aligned) {
      std::vector<gp_Pnt> line = lineOf(info.value(kTipAlignment).toObject().value(QStringLiteral("line")).toArray());
      if (line.size() > 1) {
        qDebug().noquote() << QStringLiteral("Wing tip aligned: a line of %1 points").arg(line.size());
        lines.push_back(std::move(line));
      }
    }
    if (rows->count(state) < 2) {
      return lines;
    }
    const QString id = state.text(QStringLiteral("section_id"));
    const QJsonArray panels = info.value(QStringLiteral("panels")).toArray();
    for (const QJsonValue& value : panels) {
      const QJsonObject each = value.toObject();
      if (each.value(QStringLiteral("id")).toString() != id) {
        continue;
      }
      int found = 0;
      for (const QString& part : {QStringLiteral("outline"), QStringLiteral("station")}) {
        std::vector<gp_Pnt> line = lineOf(each.value(part).toArray());
        if (line.size() > 1) {
          lines.push_back(std::move(line));
          ++found;
        }
      }
      qDebug().noquote() << QStringLiteral("Wing section %1 highlighted: %2 lines").arg(id).arg(found);
      break;
    }
    return lines;
  };

  // The point that an aligned tip has at its end: a dot that takes no click,
  // under the handles and their value boxes.
  def.pickMarkers = [place, rows](const CommandState& state, const CommandContext& model) {
    std::vector<PreviewMarker> markers;
    if (!wingTipAligned(state)) {
      return markers;
    }
    const QJsonValue point =
        wingInfo(state, model, place, *rows).value(kTipAlignment).toObject().value(QStringLiteral("end_point"));
    for (const gp_Pnt& at : lineOf(QJsonArray{point})) {
      PreviewMarker marker;
      marker.label = QObject::tr("Tip Point");
      marker.point = at;
      if (const std::optional<gp_Trsf> seen = placeSeenAt(state, model)) {
        marker.point.Transform(*seen);
      }
      marker.input = QStringLiteral("wingtip_alignment");
      markers.push_back(marker);
    }
    return markers;
  };

  // The spans, where they are not the one Span field.
  def.note = [place, rows](const CommandState& state, const CommandContext& model) -> QString {
    const QString tip = state.choice(QStringLiteral("wingtip"));
    const bool tipped = !tip.isEmpty() && tip != QLatin1String("flat");
    const bool both = state.choice(QStringLiteral("symmetry")) == QLatin1String("both");
    if (rows->count(state) < 2 && !tipped && !both) {
      return QString();
    }
    const QJsonObject info = wingInfo(state, model, place, *rows);
    if (!info.contains(QLatin1String("wingspan"))) {
      return QString(); // values that make no wing
    }
    const auto length = [&](const char* key) {
      return lengthText(info.value(QLatin1String(key)).toDouble(), model).replace(QLatin1Char(' '), QChar(0x00a0));
    };
    QStringList lines = {QObject::tr("Half span: %1").arg(length("half_span"))};
    if (tipped) {
      lines << QObject::tr("Half span with the tip: %1").arg(length("half_span_with_tip"));
    }
    lines << QObject::tr("Overall wingspan: %1").arg(length("wingspan"));
    // A winglet's length is not in the span seen from above.
    if (const QJsonObject winglet = info.value(QStringLiteral("winglet")).toObject(); !winglet.isEmpty()) {
      lines << QObject::tr("Wingspan along the wing: %1").arg(length("developed_wingspan"));
      lines << QObject::tr("Winglet's rise: %1")
                   .arg(lengthText(winglet.value(QStringLiteral("projected_height")).toDouble(), model)
                            .replace(QLatin1Char(' '), QChar(0x00a0)));
    }
    return lines.join(QLatin1Char('\n'));
  };

  def.describe = [rows](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added wing (%1), %2")
        .arg(label(kOperations, state.choice(QStringLiteral("operation"))), wingShapeText(state, *rows));
  };
  return def;
}

} // namespace mitcad::cmd
