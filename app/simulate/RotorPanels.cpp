// SPDX-License-Identifier: MIT
// The rows and pictures the studies of a rotor share: see RotorPanels.hpp.
#include "RotorPanels.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <utility>

#include <QJsonArray>
#include <QStringList>
#include <QtLogging>

#include "../MainWindow.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "FlowStudyPanels.hpp"
#include "KeptInUnit.hpp"

namespace mitcad {
namespace simulate {
namespace {

const QString kBlade = QStringLiteral("blade");
const QString kBladeProblem = QStringLiteral("blade_problem");

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

// A value of a station or of the blades in words.
QString valueText(const QJsonObject& from, const char* key, const char* unit, const Units& units) {
  const QString name = QString::fromLatin1(key);
  return flowText(name, from.value(name).toDouble(), QString::fromUtf8(unit), units);
}

// A number row's text, `value` in the model's unit; `unit` empty: as it is.
void putValue(CommandState& state, const QString& id, double value, const QString& unit, const Units& units) {
  state.setText(id, plainNumber(unit.isEmpty() ? value : toShown(value, flowUnit(unit, units))));
}

FlowPoint3 crossed(const FlowPoint3& a, const FlowPoint3& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}

} // namespace

FlowPoint3 flowPoint(const QJsonValue& value) {
  const QJsonArray at = value.toArray();
  return {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

double along(const FlowPoint3& a, const FlowPoint3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

FlowPoint3 moved(const FlowPoint3& from, const FlowPoint3& way, double by) {
  return {from[0] + by * way[0], from[1] + by * way[1], from[2] + by * way[2]};
}

QJsonObject rotorBlades(const CommandState& state) { return state.object(kBlade); }

InputDef rotationSpeedInput(const QString& tooltip) {
  return valueInput(QStringLiteral("rotation_speed"), MainWindow::tr("Rotation Speed (rpm)"), ValueKind::Unitless,
                    QStringLiteral("0"))
      .withStepMinimum(0.0)
      .withTooltip(tooltip);
}

InputDef rotorValueInput(const QString& id, const QString& label, const QString& unit, const QString& start,
                         const RotorUnits& units) {
  return valueInput(id, MainWindow::tr("%1 (%2)").arg(label, unit), ValueKind::Unitless, start)
      .withLabel([label, unit, units](const CommandState&) {
        return MainWindow::tr("%1 (%2)").arg(label, flowUnit(unit, units()).name);
      })
      // Its text as Repeat takes it to another design (mitcad#7325).
      .withKept(keptIn([unit, units](const CommandState&) { return flowUnit(unit, units()); }));
}

std::vector<InputDef> rotorAirInputs(const RotorUnits& units) {
  return {rotorValueInput(QStringLiteral("height"), MainWindow::tr("Height above the Sea"), QStringLiteral("m"),
                          QStringLiteral("0"), units)
              .withHeading(MainWindow::tr("Air"))
              .withTooltip(MainWindow::tr("The standard air is thinner higher up")),
          rotorValueInput(QStringLiteral("temperature"), MainWindow::tr("Temperature"), QStringLiteral("°C"),
                          QStringLiteral("15"), units)
              .withTooltip(MainWindow::tr("The air's temperature there"))};
}

InputDef rotorBladesNote(const RotorUnits& units, std::function<QString(const QJsonObject& blades)> direction) {
  return noteInput(QStringLiteral("blades"),
                   [units, direction = std::move(direction)](const CommandState& state) {
                     InputNote note;
                     const QJsonObject found = rotorBlades(state);
                     if (found.isEmpty()) {
                       note.notice = str(state.object(kBladeProblem), "text");
                       note.noticeLevel = NoticeLevel::Error;
                       return note;
                     }
                     const Units now = units();
                     const auto line = [&note](const QString& name, const QString& value) {
                       NoteTable::Line row;
                       row.name = name;
                       row.cells = {value};
                       note.table.lines.push_back(row);
                     };
                     line(MainWindow::tr("Blades"), QString::number(found.value(QStringLiteral("blades")).toInt()));
                     line(MainWindow::tr("Diameter"), valueText(found, "diameter", "mm", now));
                     line(MainWindow::tr("Blade start"), valueText(found, "blade_start", "mm", now));
                     note.text = direction(found);
                     QStringList notes;
                     for (const QJsonValue& value : found.value(QStringLiteral("notes")).toArray()) {
                       notes << modelMessage(value.toString());
                     }
                     note.notice = notes.join(QLatin1Char('\n'));
                     note.noticeLevel = NoticeLevel::Warning;
                     return note;
                   },
                   nullptr)
      .withHeading(MainWindow::tr("Blades as read"));
}

InputDef rotorSectionInput(const RotorUnits& units) {
  return choiceInput(QStringLiteral("section"), MainWindow::tr("Sections"), {}, QString())
      .withChoices([units](const CommandState& state) {
        QVector<QPair<QString, QString>> rows;
        const Units now = units();
        int index = 0;
        for (const QJsonValue& value : rotorBlades(state).value(QStringLiteral("stations")).toArray()) {
          const QJsonObject station = value.toObject();
          rows.append(qMakePair(QString::number(index++),
                                QStringList{valueText(station, "radius", "mm", now), valueText(station, "chord", "mm", now),
                                            valueText(station, "twist", "°", now)}
                                    .join(QLatin1Char('\t'))));
        }
        return rows;
      })
      .withChoiceColumns({MainWindow::tr("Radius"), MainWindow::tr("Chord"), MainWindow::tr("Twist")})
      .withVisible([](const CommandState& state) { return !rotorBlades(state).isEmpty(); })
      .withTooltip(MainWindow::tr("The blade by its radius: a click shows the section on the blade"));
}

InputDef rotorReverseInput() {
  return checkInput(QStringLiteral("reverse"), MainWindow::tr("Turns the Other Way"))
      .withTooltip(MainWindow::tr("Turns it the other way than its blades' edges tell"));
}

InputDef rotorBladeStartInput(const RotorUnits& units) {
  return valueInput(QStringLiteral("blade_start"), MainWindow::tr("Blade Start"), ValueKind::Length, QString())
      .withAuto([units](const CommandState& state, const CommandContext&) {
        const QJsonObject found = rotorBlades(state);
        return found.value(QStringLiteral("blade_start")).isDouble() ? valueText(found, "blade_start", "mm", units())
                                                                      : QString();
      })
      .withTooltip(MainWindow::tr("Where the blades begin, from the axis; empty: the first radius with separate blades"));
}

void putRotorPoint(CommandState& state, const QJsonObject& point, const QString& speed, const Units& units) {
  const auto put = [&](const QString& id, double start, const QString& unit) {
    putValue(state, id, point.value(id).toDouble(start), unit, units);
  };
  put(QStringLiteral("rotation_speed"), 0.0, QString());
  put(speed, 0.0, QStringLiteral("m/s"));
  put(QStringLiteral("height"), 0.0, QStringLiteral("m"));
  put(QStringLiteral("temperature"), 15.0, QStringLiteral("°C"));
  state.setChecked(QStringLiteral("reverse"), point.value(QStringLiteral("reverse")).toBool());
  const QJsonValue start = point.value(QStringLiteral("blade_start"));
  if (start.isDouble()) {
    state.setText(QStringLiteral("blade_start"), plainNumber(start.toDouble()) + QStringLiteral(" mm"));
  }
  putAxis(state, point.value(QStringLiteral("axis")).toObject());
}

QJsonObject rotorPoint(const CommandState& state, const QString& speed, const Units& units) {
  const auto model = [&](const QString& id, double start, const QString& unit) {
    const double value = state.value(id);
    return std::isfinite(value) ? toModel(value, flowUnit(unit, units)) : start;
  };
  QJsonObject point{
      {QStringLiteral("rotation_speed"), state.value(QStringLiteral("rotation_speed"))},
      {speed, model(speed, 0.0, QStringLiteral("m/s"))},
      {QStringLiteral("height"), model(QStringLiteral("height"), 0.0, QStringLiteral("m"))},
      {QStringLiteral("temperature"), model(QStringLiteral("temperature"), 15.0, QStringLiteral("°C"))}};
  if (state.checked(QStringLiteral("reverse"))) {
    point.insert(QStringLiteral("reverse"), true);
  }
  if (std::isfinite(state.value(QStringLiteral("blade_start")))) {
    point.insert(QStringLiteral("blade_start"), state.value(QStringLiteral("blade_start")));
  }
  return point;
}

void addRotorSection(ResultsMesh& mesh, const QJsonObject& station, const Units& units) {
  FlowLine line;
  for (const QJsonValue& at : station.value(QStringLiteral("section")).toArray()) {
    line.points.push_back(flowPoint(at));
  }
  if (line.points.size() < 2) {
    return;
  }
  line.points.push_back(line.points.front());
  mesh.scene.title = MainWindow::tr("Section at %1").arg(valueText(station, "radius", "mm", units));
  mesh.scene.legend = {MainWindow::tr("Chord %1, twist %2")
                           .arg(valueText(station, "chord", "mm", units), valueText(station, "twist", "°", units))};
  mesh.scene.lines.push_back(line);
}

void addWind(FlowScene& scene, const QJsonObject& rotor, const std::vector<FlowPoint3>& points, const QString& wind,
             const QString& rotation) {
  const FlowPoint3 way = flowPoint(rotor.value(QStringLiteral("wind_direction")));
  const FlowPoint3 origin =
      flowPoint(rotor.value(QStringLiteral("axis")).toObject().value(QStringLiteral("origin")));
  const double diameter = rotor.value(QStringLiteral("diameter")).toDouble();
  // Where the rotor begins and ends down the wind, and its farthest point
  // from the axis.
  double front = std::numeric_limits<double>::infinity();
  double back = -front;
  double farthest = 0.0;
  FlowPoint3 out{};
  for (const FlowPoint3& point : points) {
    const FlowPoint3 at = moved(point, origin, -1.0);
    const double down = along(at, way);
    front = std::min(front, down);
    back = std::max(back, down);
    const FlowPoint3 radial = moved(at, way, -down);
    if (const double size = std::sqrt(along(radial, radial)); size > farthest) {
      farthest = size;
      out = radial;
    }
  }
  if (!(along(way, way) > 0.5) || !(diameter > 0.0) || !(farthest > 0.0)) {
    return;
  }
  FlowArrow blows;
  blows.to = moved(origin, way, front - 0.05 * diameter);
  blows.from = moved(blows.to, way, -arrowLength(1.0, 1.0, diameter));
  blows.caption = wind;
  blows.captionAtTail = true; // its head is before the rotor
  scene.arrows.push_back(blows);

  // Clockwise is as one sees it looking into the wind: about an axis that
  // points where one looks to.
  const bool clockwise = rotor.value(QStringLiteral("rotation")).toString() == QLatin1String("clockwise");
  out = {out[0] / farthest, out[1] / farthest, out[2] / farthest};
  FlowPoint3 across = crossed(way, out);
  if (clockwise) {
    across = {-across[0], -across[1], -across[2]};
  }
  const FlowPoint3 center = moved(origin, way, 0.5 * (front + back));
  const double radius = 0.55 * diameter;
  constexpr double kFirst = 0.2; // radians from the farthest point
  constexpr double kLast = 0.9;
  constexpr int kSteps = 16;
  FlowLine arc;
  for (int i = 0; i <= kSteps; ++i) {
    const double angle = kFirst + (kLast - kFirst) * i / kSteps;
    arc.points.push_back(moved(moved(center, out, radius * std::cos(angle)), across, radius * std::sin(angle)));
  }
  FlowArrow turns;
  turns.from = arc.points.back();
  turns.to = moved(moved(turns.from, out, -0.12 * diameter * std::sin(kLast)), across, 0.12 * diameter * std::cos(kLast));
  turns.caption = rotation;
  scene.lines.push_back(arc);
  scene.arrows.push_back(turns);
}

} // namespace simulate

// ---------------------------------------------------------------------------
// The main window's side

void MainWindow::readRotorBlades(CommandState& state, const QString& rotor, const QJsonObject& set) {
  const QString study = simulationStudy();
  QJsonObject request = set;
  request.insert(QStringLiteral("query"), QStringLiteral("simulation_blade"));
  request.insert(QStringLiteral("study"), study);
  QJsonObject found;
  QJsonObject problem;
  try {
    found = queryObject(request);
  } catch (const std::exception& e) {
    problem.insert(QStringLiteral("text"), errorText(e));
  }
  state.setObject(simulate::kBlade, found);
  state.setObject(simulate::kBladeProblem, problem);
  if (found.isEmpty()) {
    qInfo().noquote() << QStringLiteral("%1 blades of %2 not read: %3")
                             .arg(rotor, study, logname::text(str(problem, "text")));
    return;
  }
  QString line = QStringLiteral("%1 blades of %2: %3 blades, %4, %5 sections")
                     .arg(rotor, study)
                     .arg(found.value(QStringLiteral("blades")).toInt())
                     .arg(str(found, "rotation"))
                     .arg(found.value(QStringLiteral("stations")).toArray().size());
  if (const QJsonArray wind = found.value(QStringLiteral("wind_direction")).toArray(); !wind.isEmpty()) {
    QStringList parts;
    for (const QJsonValue& part : wind) {
      parts << QString::number(std::round(100.0 * part.toDouble()) / 100.0 + 0.0); // no minus before a zero
    }
    line += QStringLiteral(", wind to ") + parts.join(QLatin1Char(' '));
  }
  qInfo().noquote() << line;
}

QJsonObject MainWindow::rotorAxis(const CommandState& state) const {
  if (!simulate::axisPicked(state)) {
    return QJsonObject();
  }
  const Selection& items = state.items(QStringLiteral("axis"));
  return items.isEmpty() ? state.object(QStringLiteral("kept_axis")) : itemAxis(items.first());
}

bool MainWindow::acceptRotorPoint(const CommandState& state, const QString& rotor, const QString& part,
                                  QJsonObject point, const QString& query) {
  if (simulate::axisPicked(state)) {
    const QJsonObject axis = rotorAxis(state);
    if (axis.isEmpty()) {
      showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
      return false;
    }
    point.insert(QStringLiteral("axis"), axis);
  }
  const QString study = simulationStudy();
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                        {QStringLiteral("name"), study},
                        {part, point}})) {
    qInfo().noquote() << QStringLiteral("%1 operating point refused: %2").arg(rotor, logname::text(m_lastError));
    return false;
  }
  qInfo().noquote() << QStringLiteral("%1 operating point of %2: %3")
                           .arg(rotor, study, QString::fromUtf8(compactJson(point)));
  // Blades that cannot be read with what was set right are said at once.
  try {
    static_cast<void>(queryObject({{QStringLiteral("query"), query}, {QStringLiteral("study"), study}}));
    solveFlowStudyAgain(study);
  } catch (const std::exception& e) {
    showStatus(errorText(e), NoticeLevel::Error);
  }
  return true;
}

QString MainWindow::readRotorField(const QString& study, const QJsonObject& display, const QString& kind,
                                   simulate::ResultsMesh& mesh) {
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
  mesh = simulate::ResultsMesh::of(field);
  if (mesh.empty()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  const simulate::QuantityUnit unit = simulate::flowUnit(mesh.unit, simulate::unitsFor(lengthUnit()), kind);
  for (float& value : mesh.values) {
    value = static_cast<float>(simulate::toShown(static_cast<double>(value), unit));
  }
  mesh.min = simulate::toShown(mesh.min, unit);
  mesh.max = simulate::toShown(mesh.max, unit);
  mesh.unit = unit.name;
  mesh.rigid = true;
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors"));
  return QString();
}

} // namespace mitcad
