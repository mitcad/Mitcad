// SPDX-License-Identifier: MIT
// Infill Zones (mitcad#6068; app/COMMANDS.md "Infill Zones"): the panel of
// an `infill_zones` feature, the zones of a body printed with infill
// densities of their own. The feature is made by Use in Print Settings of a
// print strength study that optimizes its infill
// (simulate/MainWindowSimulateInfill.cpp) or by a 3MF import, never from a
// button: this panel opens from its Browser row and the timeline.
//
// Each zone's infill density can be changed; its shape stays as it was
// found. A feature of more zones than the panel has fields keeps the rest
// as they are. While the panel is open the view draws the zones' outlines
// (the preview's `support_outlines`), in the body's component's
// coordinates.
#include <cmath>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

#include <gp_Pnt.hxx>

#include "../simulate/SimulationUnits.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

namespace {

// The zones the panel shows: as many as an optimization makes at most.
constexpr int kShownZones = 5;

// State objects: the feature as it was ({"body", "zones"}); the outlines of
// the shown preview ({"lines": [[[x, y, z], ...], ...]}).
const QString kFeature = QStringLiteral("feature");
const QString kOutlines = QStringLiteral("outlines");

QString zoneInput(int zone) { return QStringLiteral("density_%1").arg(zone + 1); }

QJsonArray zonesOf(const CommandState& state) {
  return state.object(kFeature).value(QStringLiteral("zones")).toArray();
}

} // namespace

CommandDef infillZonesCommand() {
  CommandDef def;
  def.id = QStringLiteral("make.infill_zones");
  def.name = QObject::tr("Infill Zones");
  def.icon = QStringLiteral("infill-zones");
  def.tooltip = QObject::tr("Zones of a body printed with infill densities of their own");
  def.keywords = {QStringLiteral("infill"), QStringLiteral("zones"),    QStringLiteral("density"),
                  QStringLiteral("print"),  QStringLiteral("modifier"), QStringLiteral("3mf")};
  def.featureType = QStringLiteral("infill_zones");
  // Made by Use in Print Settings; edited from the Browser and the timeline.
  def.hiddenInUi = true;
  for (int zone = 0; zone < kShownZones; ++zone) {
    def.inputs << valueInput(zoneInput(zone), QObject::tr("Zone %1 Infill (%)").arg(zone + 1), ValueKind::Unitless,
                             QStringLiteral("20"))
                      .withRowNote([zone](const CommandState& state, const CommandContext&) {
                        const QJsonValue share = zonesOf(state).at(zone).toObject().value(QStringLiteral("share"));
                        if (!share.isDouble()) {
                          return QString();
                        }
                        const QString number = QString::number(std::lround(100.0 * share.toDouble()));
                        //: %1 a zone's share of the infill's volume with its percent sign ("52 %").
                        return QObject::tr("%1 of the infill").arg(simulate::withUnit(number, QStringLiteral("%")));
                      })
                      .withVisible([zone](const CommandState& state) { return zone < zonesOf(state).size(); })
                      .withTooltip(QObject::tr("The infill density this zone is printed with, 0 to 100"));
  }
  def.inputs << noteInput(QStringLiteral("order"),
                          [](const CommandState& state) {
                            InputNote note;
                            const int more = static_cast<int>(zonesOf(state).size()) - kShownZones;
                            note.text = QObject::tr("Where zones overlap, the later one is printed.");
                            if (more > 0) {
                              note.text += QLatin1Char('\n') + QObject::tr("%n more zone(s) stay as they are.", nullptr, more);
                            }
                            return note;
                          },
                          nullptr);
  def.build = [](const CommandState& state, const CommandContext&) {
    QJsonArray zones = zonesOf(state);
    if (zones.isEmpty()) {
      return Built::asking(QObject::tr("Use in Print Settings of a print strength study makes the zones."));
    }
    for (int zone = 0; zone < kShownZones && zone < static_cast<int>(zones.size()); ++zone) {
      const double density = state.value(zoneInput(zone));
      if (!std::isfinite(density) || density < 0.0 || density > 100.0) {
        //: %1 the highest density with its percent sign ("100 %").
        return Built::failure(QObject::tr("An infill density is from 0 to %1.")
                                  .arg(simulate::withUnit(QStringLiteral("100"), QStringLiteral("%"))),
                              zoneInput(zone));
      }
      QJsonObject entry = zones.at(zone).toObject();
      entry.insert(QStringLiteral("density"), density);
      zones.replace(zone, entry);
    }
    return Built::of({{QStringLiteral("type"), QStringLiteral("infill_zones")},
                      {QStringLiteral("body"), state.object(kFeature).value(QStringLiteral("body"))},
                      {QStringLiteral("zones"), zones}});
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext&) {
    const QJsonArray zones = feature.value(QStringLiteral("zones")).toArray();
    state.setObject(kFeature, QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                          {QStringLiteral("zones"), zones}});
    for (int zone = 0; zone < kShownZones && zone < static_cast<int>(zones.size()); ++zone) {
      state.setText(zoneInput(zone),
                    QString::number(zones.at(zone).toObject().value(QStringLiteral("density")).toDouble(), 'g', 12));
    }
    state.setObject(kOutlines, QJsonObject());
  };
  // The zones' outlines in the shown preview, kept for the view's lines; the
  // inputs stay as they are.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject outlines{{QStringLiteral("lines"), report.value(QStringLiteral("support_outlines")).toArray()}};
    if (outlines != state.object(kOutlines)) {
      state.setObject(kOutlines, outlines);
    }
    return false;
  };
  def.viewLines = [](const CommandState& state, const CommandContext&) {
    std::vector<std::vector<gp_Pnt>> lines;
    for (const QJsonValue& outline : state.object(kOutlines).value(QStringLiteral("lines")).toArray()) {
      std::vector<gp_Pnt> line;
      for (const QJsonValue& value : outline.toArray()) {
        const QJsonArray xyz = value.toArray();
        if (xyz.size() == 3) {
          line.emplace_back(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
        }
      }
      if (line.size() > 1) {
        lines.push_back(std::move(line));
      }
    }
    return lines;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Infill zones: %1 zone(s)").arg(zonesOf(state).size());
  };
  return def;
}

} // namespace mitcad::cmd
