// SPDX-License-Identifier: MIT
// Propeller studies in the Simulate workspace (mitcad#6074, app/COMMANDS.md
// "The Simulate workspace: propeller studies"): Propeller Operating Point
// (the rotation speed, the flight speed and the air; the blades as MitCad
// reads them off the bodies, a row of them shown on the blade; the axis, the
// direction and the blades' start where the reading must be set right),
// Propeller Results (the blades colored along the radius, an arrow for the
// thrust), and a strength study's two loads from a turning propeller,
// Rotation and Propeller Load. What every flow study shares is in
// FlowStudyPanels.cpp.
#include "../MainWindow.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "AxisReference.hpp"
#include "FlowStudyPanels.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kPropeller = QStringLiteral("propeller");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kPropellerChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Thrust along the Blade"), QT_TRANSLATE_NOOP("Choice", "Angle of Attack")};

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

double valueOf(const CommandState& state, const QString& id, double fallback) {
  const double value = state.value(id);
  return std::isfinite(value) ? value : fallback;
}

simulate::FlowPoint3 pointOf(const QJsonValue& value) {
  const QJsonArray at = value.toArray();
  return {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

double along(const simulate::FlowPoint3& a, const simulate::FlowPoint3& b) {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

simulate::FlowPoint3 moved(const simulate::FlowPoint3& from, const simulate::FlowPoint3& way, double by) {
  return {from[0] + by * way[0], from[1] + by * way[1], from[2] + by * way[2]};
}

// The direction of rotation in words, from the model's word.
QString rotationText(const QString& rotation) {
  return rotation == QLatin1String("clockwise") ? MainWindow::tr("Turns clockwise seen from behind.")
                                                : MainWindow::tr("Turns counterclockwise seen from behind.");
}

} // namespace

void MainWindow::registerSimulatePropellerCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kPropeller;
  kind.resultsCommand = QStringLiteral("simulate.propeller_results");
  kind.settingsCommand = QStringLiteral("simulate.propeller_point");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showPropellerResults(study, display); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto text = [&answer, &units](const char* key, const char* unit) {
      const QString name = QString::fromLatin1(key);
      return simulate::flowText(name, answer.value(name).toDouble(), QString::fromUtf8(unit), units, kPropeller);
    };
    const QString thrust = text("thrust", "N");
    const QString power = text("power", "W");
    qInfo().noquote() << QStringLiteral("Propeller solved: %1 thrust %2, torque %3, power %4")
                             .arg(study, thrust, text("torque", "N·m"), power);
    showStatus(tr("%1 solved: thrust %2, shaft power %3.").arg(study, thrust, power), NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);

  simulate::FlowResults results;
  results.kind = kPropeller;
  results.id = QStringLiteral("simulate.propeller_results");
  results.name = tr("Propeller Results");
  results.tooltip = tr("Shows the propeller's thrust, torque and power, colors its blades and draws its curves");
  results.keywords = {QStringLiteral("propeller"), QStringLiteral("thrust"), QStringLiteral("torque"),
                      QStringLiteral("power"), QStringLiteral("efficiency")};
  results.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Colors"),
                  {{QStringLiteral("thrust_per_length"), QStringLiteral("Thrust along the Blade")},
                   {QStringLiteral("angle_of_attack"), QStringLiteral("Angle of Attack")}},
                  QStringLiteral("thrust_per_length"))
          .withTooltip(tr("What the blades are colored by along the radius")),
      simulationColorScaleInput()}; // mitcad#6725
  results.fill = [this](CommandState& state, const QJsonObject&, bool opening) {
    const QString last = str(
        m_simulationDisplays.value(simulationStudy()).value(QStringLiteral("flow")).toObject(), "quantity");
    if (opening && !last.isEmpty()) {
      state.setChoice(QStringLiteral("quantity"), last);
    }
  };
  results.display = [](const CommandState& state) {
    return QJsonObject{{QStringLiteral("quantity"), state.choice(QStringLiteral("quantity"))}};
  };
  results.lines = [](const QJsonObject& answer, const simulate::Units&) {
    QStringList lines;
    if (answer.value(QStringLiteral("solved")).toBool()) {
      lines << rotationText(str(answer, "rotation"));
      for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
        lines << modelMessage(note.toString());
      }
    }
    return lines;
  };
  m_registry->add(flowResultsCommand(results));
  m_registry->add(propellerPointCommand());
  m_registry->add(rotationLoadCommand());
  m_registry->add(propellerLoadCommand());
}

QString MainWindow::showPropellerResults(const QString& study, const QJsonObject& display) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("simulation_field")}, {QStringLiteral("study"), study}};
  const QString quantity = str(display, "quantity");
  if (!quantity.isEmpty()) {
    request.insert(QStringLiteral("quantity"), quantity);
  }
  QJsonObject field;
  try {
    field = queryObject(request);
  } catch (const std::exception& e) {
    return errorText(e);
  }
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(field);
  if (mesh.empty()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  const simulate::QuantityUnit unit = simulate::flowUnit(mesh.unit, units, kPropeller);
  for (float& value : mesh.values) {
    value = static_cast<float>(simulate::toShown(static_cast<double>(value), unit));
  }
  mesh.min = simulate::toShown(mesh.min, unit);
  mesh.max = simulate::toShown(mesh.max, unit);
  mesh.unit = unit.name;
  mesh.rigid = true;
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors"));
  mesh.title = mesh.quantity == QLatin1String("angle_of_attack") ? tr("Angle of attack")
                                                                 : tr("Thrust along the blade");
  // The thrust: an arrow along the axis from the front of the bodies, the
  // way it pulls (backward where the propeller brakes).
  const QJsonObject results = flowQuery("simulation_results", study);
  const double thrust = results.value(QStringLiteral("thrust")).toDouble();
  const double length =
      simulate::arrowLength(thrust, std::abs(thrust), results.value(QStringLiteral("diameter")).toDouble());
  if (length > 0.0) {
    const simulate::FlowPoint3 origin =
        pointOf(results.value(QStringLiteral("axis")).toObject().value(QStringLiteral("origin")));
    simulate::FlowPoint3 way = pointOf(results.value(QStringLiteral("thrust_direction")));
    if (thrust < 0.0) {
      way = {-way[0], -way[1], -way[2]};
    }
    double front = -std::numeric_limits<double>::infinity();
    for (std::size_t i = 0; i + 2 < mesh.points.size(); i += 3) {
      const simulate::FlowPoint3 at = {static_cast<double>(mesh.points[i]) - origin[0],
                                       static_cast<double>(mesh.points[i + 1]) - origin[1],
                                       static_cast<double>(mesh.points[i + 2]) - origin[2]};
      front = std::max(front, along(at, way));
    }
    if (std::isfinite(front)) {
      simulate::FlowArrow arrow;
      arrow.from = moved(origin, way, front);
      arrow.to = moved(origin, way, front + length);
      arrow.caption = tr("Thrust %1").arg(
          simulate::flowText(QStringLiteral("thrust"), thrust, QStringLiteral("N"), units, kPropeller));
      mesh.scene.arrows.push_back(arrow);
    }
  }
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Operating Point

CommandDef MainWindow::propellerPointCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.propeller_point");
  def.name = tr("Propeller Operating Point");
  def.icon = QStringLiteral("simulate-propeller");
  def.tooltip = tr("Sets the propeller's rotation and flight speeds, and shows its blades as read");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("propeller"), QStringLiteral("rpm"),
                  QStringLiteral("rotation speed"), QStringLiteral("flight speed"), QStringLiteral("blade"),
                  QStringLiteral("pitch")};
  const auto unitLabel = [this](const QString& text, const QString& unit) {
    return [this, text, unit](const CommandState&) {
      return tr("%1 (%2)").arg(text, simulate::flowUnit(unit, simulate::unitsFor(lengthUnit())).name);
    };
  };
  // Its text as Repeat takes it to another design (mitcad#7325).
  const auto kept = [this](const QString& unit) {
    return simulate::keptIn(
        [this, unit](const CommandState&) { return simulate::flowUnit(unit, simulate::unitsFor(lengthUnit())); });
  };
  const auto blade = [](const CommandState& state) { return state.object(QStringLiteral("blade")); };
  const auto read = [blade](const CommandState& state) { return !blade(state).isEmpty(); };
  def.inputs = {
      valueInput(QStringLiteral("rotation_speed"), tr("Rotation Speed (rpm)"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withKeyboardFirst()
          .withTooltip(tr("How fast the propeller turns")),
      valueInput(QStringLiteral("flight_speed"), tr("Flight Speed (m/s)"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withLabel(unitLabel(tr("Flight Speed"), QStringLiteral("m/s")))
          .withKept(kept(QStringLiteral("m/s")))
          .withTooltip(tr("The speed along the axis; 0: standing still")),
      valueInput(QStringLiteral("height"), tr("Height above the Sea (m)"), ValueKind::Unitless, QStringLiteral("0"))
          .withLabel(unitLabel(tr("Height above the Sea"), QStringLiteral("m")))
          .withKept(kept(QStringLiteral("m")))
          .withHeading(tr("Air"))
          .withTooltip(tr("The standard air is thinner higher up")),
      valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless, QStringLiteral("15"))
          .withLabel(unitLabel(tr("Temperature"), QStringLiteral("°C")))
          .withKept(kept(QStringLiteral("°C")))
          .withTooltip(tr("The air's temperature there")),
      noteInput(QStringLiteral("blades"),
                [this, blade](const CommandState& state) {
                  InputNote note;
                  const QJsonObject found = blade(state);
                  if (found.isEmpty()) {
                    note.notice = str(state.object(QStringLiteral("blade_problem")), "text");
                    note.noticeLevel = NoticeLevel::Error;
                    return note;
                  }
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  const auto line = [&note](const QString& name, const QString& value) {
                    NoteTable::Line row;
                    row.name = name;
                    row.cells = {value};
                    note.table.lines.push_back(row);
                  };
                  const auto length = [&found, &units](const char* key) {
                    return simulate::flowText(QString::fromLatin1(key), found.value(QLatin1String(key)).toDouble(),
                                              QStringLiteral("mm"), units);
                  };
                  line(tr("Blades"), QString::number(found.value(QStringLiteral("blades")).toInt()));
                  line(tr("Diameter"), length("diameter"));
                  line(tr("Blade start"), length("blade_start"));
                  note.text = rotationText(str(found, "rotation"));
                  QStringList notes;
                  for (const QJsonValue& value : found.value(QStringLiteral("notes")).toArray()) {
                    notes << modelMessage(value.toString());
                  }
                  note.notice = notes.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withHeading(tr("Blades as read")),
      choiceInput(QStringLiteral("section"), tr("Sections"), {}, QString())
          .withChoices([this, blade](const CommandState& state) {
            Choices rows;
            const simulate::Units units = simulate::unitsFor(lengthUnit());
            const auto text = [&units](const QJsonObject& station, const char* key, const char* unit) {
              const QString name = QString::fromLatin1(key);
              return simulate::flowText(name, station.value(name).toDouble(), QString::fromUtf8(unit), units);
            };
            int index = 0;
            for (const QJsonValue& value : blade(state).value(QStringLiteral("stations")).toArray()) {
              const QJsonObject station = value.toObject();
              rows.append(qMakePair(QString::number(index++),
                                    QStringList{text(station, "radius", "mm"), text(station, "chord", "mm"),
                                                text(station, "twist", "°")}
                                        .join(QLatin1Char('\t'))));
            }
            return rows;
          })
          .withChoiceColumns({tr("Radius"), tr("Chord"), tr("Twist")})
          .withVisible(read)
          .withTooltip(tr("The blade by its radius: a click shows the section on the blade")),
      simulate::axisFromInput().withHeading(tr("Set right")),
      simulate::axisPickInput(),
      checkInput(QStringLiteral("reverse"), tr("Turns the Other Way"))
          .withTooltip(tr("Turns it the other way than its blades' edges tell")),
      valueInput(QStringLiteral("blade_start"), tr("Blade Start"), ValueKind::Length, QString())
          .withAuto([this](const CommandState& state, const CommandContext&) {
            const QJsonValue start = state.object(QStringLiteral("blade")).value(QStringLiteral("blade_start"));
            return start.isDouble() ? simulate::flowText(QStringLiteral("blade_start"), start.toDouble(),
                                                         QStringLiteral("mm"), simulate::unitsFor(lengthUnit()))
                                    : QString();
          })
          .withTooltip(tr("Where the blades begin, from the axis; empty: the first radius with separate blades")),
  };
  // The blades as the study's bodies give them now.
  const auto readBlades = [this](CommandState& state) {
    const QString study = simulationStudy();
    QJsonObject found;
    QJsonObject problem;
    try {
      found = queryObject(
          {{QStringLiteral("query"), QStringLiteral("simulation_blade")}, {QStringLiteral("study"), study}});
    } catch (const std::exception& e) {
      problem.insert(QStringLiteral("text"), errorText(e));
    }
    state.setObject(QStringLiteral("blade"), found);
    state.setObject(QStringLiteral("blade_problem"), problem);
    qInfo().noquote() << (found.isEmpty()
                              ? QStringLiteral("Propeller blades of %1 not read: %2").arg(study, logname::text(str(problem, "text")))
                              : QStringLiteral("Propeller blades of %1: %2 blades, %3, %4 sections")
                                    .arg(study)
                                    .arg(found.value(QStringLiteral("blades")).toInt())
                                    .arg(str(found, "rotation"))
                                    .arg(found.value(QStringLiteral("stations")).toArray().size()));
  };
  def.init = [this, readBlades](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QJsonObject point = study.value(kPropeller).toObject();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto put = [&](const char* key, double fallback, const QString& unit) {
      const QString id = QString::fromLatin1(key);
      const double value = point.value(id).toDouble(fallback);
      state.setText(id, plainNumber(unit.isEmpty() ? value : simulate::toShown(value, simulate::flowUnit(unit, units))));
    };
    put("rotation_speed", 0.0, QString());
    put("flight_speed", 0.0, QStringLiteral("m/s"));
    put("height", 0.0, QStringLiteral("m"));
    put("temperature", 15.0, QStringLiteral("°C"));
    state.setChecked(QStringLiteral("reverse"), point.value(QStringLiteral("reverse")).toBool());
    if (point.value(QStringLiteral("blade_start")).isDouble()) {
      state.setText(QStringLiteral("blade_start"),
                    plainNumber(point.value(QStringLiteral("blade_start")).toDouble()) + QStringLiteral(" mm"));
    }
    simulate::putAxis(state, point.value(QStringLiteral("axis")).toObject());
    readBlades(state);
  };
  def.modelChanged = [readBlades](CommandState& state, const CommandContext&) { readBlades(state); };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(QStringLiteral("rotation_speed")) > 0.0)) {
      return Built::failure(tr("Set how fast the propeller turns."), QStringLiteral("rotation_speed"));
    }
    if (simulate::axisMissing(state)) {
      return Built::asking(tr("Pick the axis the propeller turns about."), QStringLiteral("axis"));
    }
    return Built::of(QJsonObject{{QStringLiteral("section"), state.choice(QStringLiteral("section"))},
                                 {QStringLiteral("stations"), state.object(QStringLiteral("blade"))
                                                                  .value(QStringLiteral("stations"))}});
  };
  // The chosen section where it lies on the first blade.
  def.acceptPreview = [this](const QJsonObject& asked) {
    const QString section = str(asked, "section");
    const QJsonObject station =
        section.isEmpty() ? QJsonObject()
                          : asked.value(QStringLiteral("stations")).toArray().at(section.toInt()).toObject();
    simulate::ResultsMesh mesh;
    simulate::FlowLine line;
    for (const QJsonValue& at : station.value(QStringLiteral("section")).toArray()) {
      line.points.push_back(pointOf(at));
    }
    if (line.points.size() > 1) {
      line.points.push_back(line.points.front());
      const simulate::Units units = simulate::unitsFor(lengthUnit());
      const auto text = [&station, &units](const char* key, const char* unit) {
        const QString name = QString::fromLatin1(key);
        return simulate::flowText(name, station.value(name).toDouble(), QString::fromUtf8(unit), units);
      };
      mesh.study = simulationStudy();
      mesh.quantity = QStringLiteral("section");
      mesh.rigid = true;
      mesh.scene.title = tr("Section at %1").arg(text("radius", "mm"));
      mesh.scene.legend = {tr("Chord %1, twist %2").arg(text("chord", "mm"), text("twist", "°"))};
      mesh.scene.lines.push_back(line);
    }
    showFlowSetting(mesh);
    return QString();
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto model = [&state, &units](const char* key, double fallback, const QString& unit) {
      const simulate::QuantityUnit shown = simulate::flowUnit(unit, units);
      return simulate::toModel(valueOf(state, QString::fromLatin1(key), simulate::toShown(fallback, shown)), shown);
    };
    QJsonObject point{{QStringLiteral("rotation_speed"), state.value(QStringLiteral("rotation_speed"))},
                      {QStringLiteral("flight_speed"), model("flight_speed", 0.0, QStringLiteral("m/s"))},
                      {QStringLiteral("height"), model("height", 0.0, QStringLiteral("m"))},
                      {QStringLiteral("temperature"), model("temperature", 15.0, QStringLiteral("°C"))}};
    if (state.checked(QStringLiteral("reverse"))) {
      point.insert(QStringLiteral("reverse"), true);
    }
    if (std::isfinite(state.value(QStringLiteral("blade_start")))) {
      point.insert(QStringLiteral("blade_start"), state.value(QStringLiteral("blade_start")));
    }
    if (simulate::axisPicked(state)) {
      const Selection& items = state.items(QStringLiteral("axis"));
      const QJsonObject axis = items.isEmpty() ? state.object(QStringLiteral("kept_axis")) : itemAxis(items.first());
      if (axis.isEmpty()) {
        showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
        return false;
      }
      point.insert(QStringLiteral("axis"), axis);
    }
    if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                          {QStringLiteral("name"), study},
                          {kPropeller, point}})) {
      qInfo().noquote() << QStringLiteral("Propeller operating point refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Propeller operating point of %1: %2")
                             .arg(study, QString::fromUtf8(compactJson(point)));
    // Blades that cannot be read with what was set right are said at once.
    try {
      static_cast<void>(queryObject(
          {{QStringLiteral("query"), QStringLiteral("simulation_blade")}, {QStringLiteral("study"), study}}));
      solveFlowStudyAgain(study);
    } catch (const std::exception& e) {
      showStatus(errorText(e), NoticeLevel::Error);
    }
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// A strength study's loads from a turning propeller

namespace {

// The stems of the names OK gives.
const QString kRotationStem = QStringLiteral("Rotation");
const QString kPropellerStem = QStringLiteral("Propeller");

} // namespace

CommandDef MainWindow::rotationLoadCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.rotation");
  def.name = tr("Rotation");
  def.icon = QStringLiteral("simulate-rotation");
  def.tooltip = tr("The centrifugal force of the study's bodies turning about an axis");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("centrifugal"),
                  QStringLiteral("rpm"), QStringLiteral("spin")};
  def.editedKind = QStringLiteral("simulation load");
  def.inputs = {
      simulationNameInput(kRotationStem),
      selectionInput(QStringLiteral("axis"), tr("Axis"), SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withActiveWhenShown()
          .withTooltip(tr("What the bodies turn about and the load follows: a cylindrical face, an axis or a circular edge")),
      valueInput(QStringLiteral("speed"), tr("Speed (rpm)"), ValueKind::Unitless, QStringLiteral("1000"))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("How fast the bodies turn; the materials need their density")),
      simulationLoadCaseInput(),
  };
  def.load = [](const QJsonObject& item, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), item);
    const QJsonObject follows = item.value(QStringLiteral("axis_reference")).toObject();
    simulate::loadAxis(item, cmd::itemOf(follows.value(QStringLiteral("reference")), context), state);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setText(QStringLiteral("speed"), plainNumber(item.value(QStringLiteral("speed")).toDouble()));
  };
  // The rotation of the panel's inputs, without its name; empty while the
  // pick gives no axis.
  const auto itemOf = [this](const CommandState& state) {
    QJsonObject load{{QStringLiteral("type"), QStringLiteral("rotation")},
                     {QStringLiteral("speed"), state.value(QStringLiteral("speed"))}};
    return putSimulationAxis(state, load) ? load : QJsonObject();
  };
  def.build = [this, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (state.items(QStringLiteral("axis")).isEmpty() && state.object(QStringLiteral("kept_axis")).isEmpty()) {
      return Built::asking(tr("Pick the axis the bodies turn about."), QStringLiteral("axis"));
    }
    if (!(state.value(QStringLiteral("speed")) > 0.0)) {
      return Built::failure(tr("Set how fast the bodies turn."), QStringLiteral("speed"));
    }
    // Drawn before OK (mitcad#6728).
    const QJsonObject load = itemOf(state);
    return Built::of(load.isEmpty() ? QJsonObject() : simulationItemDraft(state, false, kRotationStem, load));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    const QJsonObject load = itemOf(state);
    if (load.isEmpty()) {
      showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
      return false;
    }
    return acceptSimulationItem(state, simulationItemDraft(state, false, kRotationStem, load));
  };
  return def;
}

CommandDef MainWindow::propellerLoadCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.propeller_load");
  def.name = tr("Propeller Load");
  def.icon = QStringLiteral("simulate-propeller");
  def.tooltip = tr("What the air does to a propeller's blades at a propeller study's operating point");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("propeller"),
                  QStringLiteral("thrust"), QStringLiteral("blade"), QStringLiteral("air")};
  def.editedKind = QStringLiteral("simulation load");
  const auto studies = [this] {
    QStringList names;
    for (const QJsonValue& value : m_snapshot.simulationStudies) {
      if (str(value.toObject(), "kind") == kPropeller) {
        names << str(value.toObject(), "name");
      }
    }
    return names;
  };
  def.inputs = {
      simulationNameInput(kPropellerStem),
      choiceInput(QStringLiteral("propeller_study"), tr("Propeller Study"), {}, QString())
          .withChoices([studies](const CommandState&) {
            Choices choices;
            for (const QString& name : studies()) {
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withTooltip(tr("The propeller study whose blade loads act on the bodies the two studies share")),
      simulationLoadCaseInput(),
  };
  def.init = [studies](CommandState& state, const CommandContext&) {
    const QStringList names = studies();
    state.setChoice(QStringLiteral("propeller_study"), names.isEmpty() ? QString() : names.last());
  };
  def.load = [](const QJsonObject& item, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), item);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setChoice(QStringLiteral("propeller_study"), str(item, "propeller_study"));
  };
  const auto itemOf = [](const CommandState& state) {
    return QJsonObject{{QStringLiteral("type"), kPropeller},
                       {QStringLiteral("study"), state.choice(QStringLiteral("propeller_study"))}};
  };
  def.build = [this, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (state.choice(QStringLiteral("propeller_study")).isEmpty()) {
      return Built::failure(tr("Make a propeller study of the same bodies first, on the Propeller tab."),
                            QStringLiteral("propeller_study"));
    }
    // Drawn before OK (mitcad#6728).
    return Built::of(simulationItemDraft(state, false, kPropellerStem, itemOf(state)));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    return acceptSimulationItem(state, simulationItemDraft(state, false, kPropellerStem, itemOf(state)));
  };
  return def;
}

} // namespace mitcad
