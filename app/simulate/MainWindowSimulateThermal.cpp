// SPDX-License-Identifier: MIT
// The Simulate workspace's thermal conditions (mitcad#3277; app/COMMANDS.md "The
// Simulate workspace", core/model-api/src/reference/simulation.md "Thermal simulation
// studies"): Temperature, Convection, Heat Flux, Heat Generation and
// Radiation, each a panel whose OK puts the condition into the current
// study's `thermal` list with edit_simulation_study. The Browser's rows of
// a study's thermal conditions open these panels and delete the
// conditions through runSimulationAction (MainWindowSimulate.cpp). The
// values show in the design's units (mitcad#3332, SimulationUnits.hpp): °C,
// W/m², W/m³ and W/(m²·K) in a metric design, °F, BTU/(h·ft²), BTU/(h·ft³)
// and BTU/(h·ft²·°F) in an inch design; the model keeps the metric ones.
// The defaults below are in the model's units: an inch design starts at the
// same quantity in its own (mitcad#7321, simulate::startsIn).
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"
#include "ThermalTimes.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

namespace mitcad {
namespace {

// The thermal conditions' types with a panel: the type, the command, its
// icon and the stem of the names the panel gives.
struct ThermalType {
  const char* type;
  const char* command;
  const char* icon;
  const char* stem;
};
constexpr ThermalType kThermalTypes[] = {
    {"temperature", "simulate.temperature", "simulate-temperature", "Temperature"},
    {"convection", "simulate.convection", "simulate-convection", "Convection"},
    {"heat_flux", "simulate.heat_flux", "simulate-heat-flux", "HeatFlux"},
    {"heat_generation", "simulate.heat_generation", "simulate-heat-generation", "HeatGeneration"},
    {"radiation", "simulate.radiation", "simulate-radiation", "Radiation"},
};

// The faces, edges and vertices a pick names, as the study keeps them.
QJsonObject thermalEntities(const Selection& items) {
  QJsonArray faces;
  QJsonArray edges;
  QJsonArray vertices;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Face) {
      faces.append(item.name);
    } else if (item.kind == SelectKind::Edge) {
      edges.append(item.name);
    } else if (item.kind == SelectKind::Vertex) {
      vertices.append(item.name);
    }
  }
  QJsonObject entities;
  if (!faces.isEmpty()) {
    entities.insert(QStringLiteral("faces"), faces);
  }
  if (!edges.isEmpty()) {
    entities.insert(QStringLiteral("edges"), edges);
  }
  if (!vertices.isEmpty()) {
    entities.insert(QStringLiteral("vertices"), vertices);
  }
  return entities;
}

// The picks of a kept condition, on the study's first body (the names are
// the model's; the body only places the pick's highlight).
Selection thermalItems(const QJsonObject& item, const QString& body) {
  Selection items;
  const std::pair<const char*, SelectKind> kinds[] = {
      {"faces", SelectKind::Face}, {"edges", SelectKind::Edge}, {"vertices", SelectKind::Vertex}};
  for (const auto& [key, kind] : kinds) {
    for (const QJsonValue& name : item.value(QLatin1String(key)).toArray()) {
      items.append(SelectionItem{kind, body, name.toString(), QString()});
    }
  }
  return items;
}

QString thermalNumber(double value) { return QString::number(value, 'g', 12); }

// The unit of a value of a thermal condition, by its key; none for the
// emissivity.
const simulate::QuantityUnit* thermalUnit(const simulate::Units& units, const QString& key) {
  if (key == QStringLiteral("temperature") || key == QStringLiteral("ambient")) {
    return &units.temperature;
  }
  if (key == QStringLiteral("coefficient")) {
    return &units.convection;
  }
  if (key == QStringLiteral("flux")) {
    return &units.heatFlux;
  }
  if (key == QStringLiteral("power")) {
    return &units.heatGeneration;
  }
  return nullptr;
}

// A value of the panel in the model's unit: what was typed in the shown
// unit, or the model's `fallback` when nothing was.
double thermalModelValue(const CommandState& state, const simulate::Units& units, const QString& key,
                         double fallback) {
  const double value = state.value(key);
  if (!std::isfinite(value)) {
    return fallback;
  }
  const simulate::QuantityUnit* unit = thermalUnit(units, key);
  return unit == nullptr ? value : simulate::toModel(value, *unit);
}

} // namespace

void MainWindow::registerSimulateThermalCommands() {
  for (const ThermalType& type : kThermalTypes) {
    m_registry->add(simulationThermalCommand(QString::fromLatin1(type.type)));
  }
}

CommandDef MainWindow::simulationThermalCommand(const QString& type) {
  const ThermalType* found = &kThermalTypes[0];
  for (const ThermalType& candidate : kThermalTypes) {
    if (type == QLatin1String(candidate.type)) {
      found = &candidate;
    }
  }
  CommandDef def;
  def.id = QString::fromLatin1(found->command);
  def.icon = QString::fromLatin1(found->icon);
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("thermal"), QStringLiteral("heat"),
                  QStringLiteral("temperature"), QStringLiteral("boundary condition")};
  // An edit logs "Editing simulation thermal condition Hot with Temperature".
  def.editedKind = QStringLiteral("simulation thermal condition");
  const QString stem = QString::fromLatin1(found->stem);
  const bool generation = type == QStringLiteral("heat_generation");
  // Convection and Radiation also take whole bodies (mitcad#5947): a body
  // picked in Faces is all its outer faces, kept as the body.
  const bool wholeBodies = type == QStringLiteral("convection") || type == QStringLiteral("radiation");
  SelectFilter entities = wholeBodies ? (SelectKind::Face | SelectKind::Body) : SelectFilter(SelectKind::Face);
  if (type == QStringLiteral("temperature")) {
    def.name = tr("Temperature");
    def.tooltip = tr("Holds faces, edges or vertices of a thermal study's bodies at a temperature");
    entities = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex;
  } else if (type == QStringLiteral("convection")) {
    def.name = tr("Convection");
    def.tooltip = tr("Cools or warms faces by a surrounding fluid");
  } else if (type == QStringLiteral("heat_flux")) {
    def.name = tr("Heat Flux");
    def.tooltip = tr("Heat flowing into faces, per area");
  } else if (generation) {
    def.name = tr("Heat Generation");
    def.tooltip = tr("Heat made inside bodies, per volume");
  } else {
    def.name = tr("Radiation");
    def.tooltip = tr("Heat radiated from faces to their surroundings");
  }
  def.inputs.push_back(simulationNameInput(stem));
  if (generation) {
    def.inputs.push_back(selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
                             .withTooltip(tr("The bodies that make the heat; none: every body of the study")));
  } else {
    def.inputs.push_back(selectionInput(QStringLiteral("where"), tr("Faces"), entities, 1, 0)
                             .withTooltip(type == QStringLiteral("temperature")
                                              ? tr("Faces, edges or vertices of the study's bodies")
                                          : wholeBodies ? tr("Faces of the study's bodies, or whole bodies")
                                                        : tr("Faces of the study's bodies")));
  }
  if (type == QStringLiteral("temperature")) {
    // Heat drawn into a line or a point has no finite temperature there:
    // the smaller the elements, the hotter the body.
    const auto thin = [](const CommandState& state) {
      const Selection picked = state.items(QStringLiteral("where"));
      return std::any_of(picked.cbegin(), picked.cend(), [](const SelectionItem& item) {
        return item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
      });
    };
    def.inputs.push_back(noteInput(
                             QStringLiteral("thin_hold"),
                             [](const CommandState&) {
                               InputNote note;
                               note.notice = MainWindow::tr("Heat that flows only through an edge or a vertex gives "
                                                            "temperatures that depend on the element size. Pick a face "
                                                            "as large as the real contact.");
                               note.noticeLevel = NoticeLevel::Warning;
                               return note;
                             },
                             nullptr)
                             .withVisible(thin));
  }
  // A value's label with the design's unit of its quantity (mitcad#3332).
  const auto unitLabel = [this](const QString& text, simulate::QuantityUnit simulate::Units::* quantity) {
    return [this, text, quantity](const CommandState&) {
      return tr("%1 (%2)").arg(text, (simulate::unitsFor(lengthUnit()).*quantity).name);
    };
  };
  // Its text as Make Default and Repeat keep it (mitcad#7325).
  const auto kept = [this](simulate::QuantityUnit simulate::Units::* quantity) {
    return simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, quantity);
  };
  if (type == QStringLiteral("temperature")) {
    def.inputs.push_back(valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless,
                                    QStringLiteral("100"))
                             .withLabel(unitLabel(tr("Temperature"), &simulate::Units::temperature))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
                             .withKept(kept(&simulate::Units::temperature))
                             .withTooltip(tr("°C in a metric design, °F in an inch design")));
  } else if (type == QStringLiteral("convection")) {
    def.inputs.push_back(valueInput(QStringLiteral("coefficient"), tr("Coefficient (W/(m²·K))"),
                                    ValueKind::Unitless, QStringLiteral("25"))
                             .withLabel(unitLabel(tr("Coefficient"), &simulate::Units::convection))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::convection))
                             .withKept(kept(&simulate::Units::convection))
                             .withTooltip(tr("Still air is about 3 to 10 W/(m²·K) on most parts, moving air 25 to 250")));
    def.inputs.push_back(valueInput(QStringLiteral("ambient"), tr("Fluid Temperature (°C)"), ValueKind::Unitless,
                                    QStringLiteral("20"))
                             .withLabel(unitLabel(tr("Fluid Temperature"), &simulate::Units::temperature))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
                             .withKept(kept(&simulate::Units::temperature))
                             .withTooltip(tr("The fluid's temperature away from the faces")));
  } else if (type == QStringLiteral("heat_flux")) {
    def.inputs.push_back(valueInput(QStringLiteral("flux"), tr("Heat Flux (W/m²)"), ValueKind::Unitless,
                                    QStringLiteral("1000"))
                             .withLabel(unitLabel(tr("Heat Flux"), &simulate::Units::heatFlux))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::heatFlux))
                             .withKept(kept(&simulate::Units::heatFlux))
                             .withTooltip(tr("Into the body; negative takes heat out")));
  } else if (generation) {
    def.inputs.push_back(valueInput(QStringLiteral("power"), tr("Power (W/m³)"), ValueKind::Unitless,
                                    QStringLiteral("100000"))
                             .withLabel(unitLabel(tr("Power"), &simulate::Units::heatGeneration))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::heatGeneration))
                             .withKept(kept(&simulate::Units::heatGeneration))
                             .withTooltip(tr("The heat made per volume")));
  } else {
    def.inputs.push_back(valueInput(QStringLiteral("emissivity"), tr("Emissivity"), ValueKind::Unitless,
                                    QStringLiteral("0.9"))
                             .withTooltip(tr("Above 0 and at most 1: 1 radiates as a black body")));
    def.inputs.push_back(valueInput(QStringLiteral("ambient"), tr("Surroundings (°C)"), ValueKind::Unitless,
                                    QStringLiteral("20"))
                             .withLabel(unitLabel(tr("Surroundings"), &simulate::Units::temperature))
                             .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
                             .withKept(kept(&simulate::Units::temperature))
                             .withTooltip(tr("The temperature of what the faces radiate to")));
    // Every face radiates as if nothing stood before it (view factor 1).
    def.inputs.push_back(noteInput(
        QStringLiteral("sees_only_surroundings"),
        [](const CommandState&) {
          InputNote note;
          note.text = MainWindow::tr("Each face radiates as if it saw only the surroundings. Fins, channels and "
                                     "cavities whose faces see each other get warmer than shown: pick only the "
                                     "outline around them.");
          return note;
        },
        nullptr));
  }
  // Of a study over time: constant, on for a time, or by a table
  // (mitcad#6152, MainWindowSimulateTransient.cpp).
  addConditionTimeInputs(def, type);
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  def.load = [this, wholeBodies](const QJsonObject& item, CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    state.setObject(QStringLiteral("edited"), item);
    state.setText(QStringLiteral("name"), str(item, "name"));
    Selection where = thermalItems(item, str(item, "body"));
    Selection bodies;
    for (const QJsonValue& body : item.value(QStringLiteral("bodies")).toArray()) {
      bodies.append(SelectionItem{SelectKind::Body, body.toString(), QString(), QString()});
    }
    // A whole body's convection or radiation: the body in Faces.
    if (wholeBodies) {
      where.append(bodies);
      bodies.clear();
    }
    state.setItems(QStringLiteral("where"), where);
    state.setItems(QStringLiteral("bodies"), bodies);
    for (const char* key : {"temperature", "coefficient", "ambient", "flux", "power", "emissivity"}) {
      const QString id = QString::fromLatin1(key);
      if (item.contains(id)) {
        const double value = item.value(id).toDouble();
        const simulate::QuantityUnit* unit = thermalUnit(units, id);
        state.setText(id, thermalNumber(unit == nullptr ? value : simulate::toShown(value, *unit)));
      }
    }
    loadConditionTimes(item, state);
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    const QString kind = str(m_snapshot.simulationStudy(simulationStudy()), "kind");
    if (kind != QStringLiteral("thermal")) {
      return Built::failure(MainWindow::tr("Thermal conditions belong to a thermal study: add one with New Study."));
    }
    return conditionTimes(state);
  };
  def.accept = [this, type, stem, generation, wholeBodies](const CommandState& state, const CommandContext&) {
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    const QString study = edited.isEmpty() ? simulationStudy() : str(edited, "study");
    QString name = state.text(QStringLiteral("name")).trimmed();
    if (name.isEmpty()) {
      name = simulationDefaultName(state, stem);
    }
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto thermalValue = [&state, &units](const QString& key, double fallback) {
      return thermalModelValue(state, units, key, fallback);
    };
    QJsonObject item = generation ? QJsonObject() : thermalEntities(state.items(QStringLiteral("where")));
    item.insert(QStringLiteral("name"), name);
    item.insert(QStringLiteral("type"), type);
    if (wholeBodies) {
      // The bodies picked in Faces, kept as bodies (mitcad#5947).
      QJsonArray bodies;
      for (const SelectionItem& picked : state.items(QStringLiteral("where"))) {
        if (picked.kind == SelectKind::Body && !bodies.contains(picked.owner)) {
          bodies.append(picked.owner);
        }
      }
      if (!bodies.isEmpty()) {
        item.insert(QStringLiteral("bodies"), bodies);
      }
    }
    if (generation) {
      QJsonArray bodies;
      for (const SelectionItem& body : state.items(QStringLiteral("bodies"))) {
        if (!bodies.contains(body.owner)) {
          bodies.append(body.owner);
        }
      }
      if (!bodies.isEmpty()) {
        item.insert(QStringLiteral("bodies"), bodies);
      }
      item.insert(QStringLiteral("power"), thermalValue(QStringLiteral("power"), 0.0));
    } else if (type == QStringLiteral("temperature")) {
      item.insert(QStringLiteral("temperature"), thermalValue(QStringLiteral("temperature"), 20.0));
    } else if (type == QStringLiteral("convection")) {
      item.insert(QStringLiteral("coefficient"), thermalValue(QStringLiteral("coefficient"), 25.0));
      item.insert(QStringLiteral("ambient"), thermalValue(QStringLiteral("ambient"), 20.0));
    } else if (type == QStringLiteral("heat_flux")) {
      item.insert(QStringLiteral("flux"), thermalValue(QStringLiteral("flux"), 0.0));
    } else {
      item.insert(QStringLiteral("emissivity"), thermalValue(QStringLiteral("emissivity"), 0.9));
      item.insert(QStringLiteral("ambient"), thermalValue(QStringLiteral("ambient"), 20.0));
    }
    const QJsonArray times = conditionTimes(state).def.value(QStringLiteral("time_table")).toArray();
    if (!times.isEmpty()) {
      item.insert(QStringLiteral("time_table"), times);
    }
    if (!putSimulationItem(study, QStringLiteral("thermal"), edited.isEmpty() ? name : str(edited, "name"), item)) {
      qInfo().noquote() << QStringLiteral("Simulation thermal condition refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    setSimulationStudy(study);
    qInfo().noquote() << QStringLiteral("Simulation thermal condition %1 in %2: %3 %4")
                             .arg(edited.isEmpty() ? QStringLiteral("added") : QStringLiteral("edited"), study, name,
                                  type);
    if (!times.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Simulation thermal condition %1 over time: %2")
                               .arg(name, simulate::timeTableText(times, simulate::timeUnit(QStringLiteral("s"))));
    }
    if (wholeBodies && item.contains(QStringLiteral("bodies"))) {
      QStringList whole;
      for (const QJsonValue& body : item.value(QStringLiteral("bodies")).toArray()) {
        whole << body.toString();
      }
      qInfo().noquote() << QStringLiteral("Simulation thermal condition %1 on whole bodies: %2")
                               .arg(name, whole.join(QStringLiteral(", ")));
    }
    return true;
  };
  return def;
}

} // namespace mitcad
