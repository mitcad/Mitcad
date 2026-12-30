// SPDX-License-Identifier: MIT
// Vibration studies in the Simulate workspace (mitcad#6852, app/COMMANDS.md
// "The Simulate workspace: vibration studies"; core/model-api/src/reference/simulation.md
// "Simulation: vibration"):
//
// - Shaking: what shakes the bodies: the study's loads, each with a phase
//   when it has one, all supports together, or the supports at random by a
//   spectrum;
// - Frequencies and Damping: the range, the damping with what is usual for
//   metal, bolted and printed parts, and modes with a damping of their own;
// - Vibration Results: the largest stress of the range on the bodies, the
//   shape at a frequency played with its phase, the largest values, and the
//   curve of the bodies or of a picked point with its peaks named by mode.
//
// The study is one of m_flowKinds, whose hooks (its picture, its Results
// panel, the end of a solve) are not only a flow study's; it is no flow study
// (simulate::isFlowKind). Its tables and charts are in VibrationResults.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "FlowStudyPanels.hpp"
#include "ModeShapes.hpp"
#include "PickedProbes.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"
#include "VibrationResults.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <memory>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kVibration = QStringLiteral("vibration");
// Shaking's inputs.
const QString kShaking = QStringLiteral("shaking");
const QString kPhases = QStringLiteral("phases");
const QString kLoad = QStringLiteral("load");
const QString kPhase = QStringLiteral("phase");
const QString kDirection = QStringLiteral("direction");
const QString kAlong = QStringLiteral("along");
const QString kMotion = QStringLiteral("motion");
const QString kSpectrum = QStringLiteral("spectrum");
const QString kFrequency = QStringLiteral("frequency");
const QString kDensity = QStringLiteral("density");
// The study's direction as the panel read it, and the choice it stands for.
const QString kKept = QStringLiteral("kept_direction");
// Frequencies and Damping's list of modes.
const QString kModes = QStringLiteral("mode_damping");
const QString kMode = QStringLiteral("mode");
const QString kDamping = QStringLiteral("damping");
// Vibration Results' inputs and its objects.
const QString kQuantity = QStringLiteral("quantity");
const QString kShape = QStringLiteral("shape_at");
const QString kOther = QStringLiteral("other");
const QString kCurveOf = QStringLiteral("curve_of");
const QString kCurve = QStringLiteral("curve");
const QString kResults = QStringLiteral("results");
const QString kProbes = QStringLiteral("probes");

// The choices' labels: those of a fixed list are given in English to the
// panels, which translate them in the "Choice" context, the others by
// choiceText.
[[maybe_unused]] const char* const kVibrationChoices[] = {
    // What shakes the bodies.
    QT_TRANSLATE_NOOP("Choice", "Loads"),
    QT_TRANSLATE_NOOP("Choice", "Supports"),
    QT_TRANSLATE_NOOP("Choice", "Supports at Random"),
    QT_TRANSLATE_NOOP("Choice", "X"),
    QT_TRANSLATE_NOOP("Choice", "Y"),
    QT_TRANSLATE_NOOP("Choice", "Z"),
    QT_TRANSLATE_NOOP("Choice", "Along Axis or Edge"),
    QT_TRANSLATE_NOOP("Choice", "Acceleration"),
    QT_TRANSLATE_NOOP("Choice", "Displacement"),
    QT_TRANSLATE_NOOP("Choice", "Speed"),
    QT_TRANSLATE_NOOP("Choice", "Choose a load"),
    // What the view shows.
    QT_TRANSLATE_NOOP("Choice", "Largest stress"),
    QT_TRANSLATE_NOOP("Choice", "Frequency of the largest stress"),
    QT_TRANSLATE_NOOP("Choice", "Largest displacement"),
    QT_TRANSLATE_NOOP("Choice", "Largest acceleration"),
    QT_TRANSLATE_NOOP("Choice", "Stress at the frequency"),
    QT_TRANSLATE_NOOP("Choice", "Displacement at the frequency"),
    QT_TRANSLATE_NOOP("Choice", "Acceleration at the frequency"),
    QT_TRANSLATE_NOOP("Choice", "Three times the RMS stress"),
    QT_TRANSLATE_NOOP("Choice", "Three times the RMS displacement"),
    QT_TRANSLATE_NOOP("Choice", "Three times the RMS acceleration"),
    QT_TRANSLATE_NOOP("Choice", "RMS stress"),
    QT_TRANSLATE_NOOP("Choice", "RMS displacement"),
    QT_TRANSLATE_NOOP("Choice", "RMS acceleration"),
    // The frequency of the shape.
    QT_TRANSLATE_NOOP("Choice", "Another Frequency"),
    QT_TRANSLATE_NOOP("Choice", "Exaggerated"),
    QT_TRANSLATE_NOOP("Choice", "Actual"),
    // The curve.
    QT_TRANSLATE_NOOP("Choice", "All Bodies"),
    QT_TRANSLATE_NOOP("Choice", "Stress"),
    QT_TRANSLATE_NOOP("Choice", "Displacement density"),
    QT_TRANSLATE_NOOP("Choice", "Acceleration density")};

QString choiceText(const char* label) { return QCoreApplication::translate("Choice", label); }

QString vibrationNumber(double value) { return QString::number(value, 'g', 12); }

QString rowKey(const QString& list, int row, const QString& input) { return CommandState::rowKey(list, row, input); }

bool chosen(const CommandState& state, const QString& input, const char* option) {
  return state.choice(input) == QLatin1String(option);
}

// Whether an input has a number typed.
bool numberTyped(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// The names of the study's loads that can swing, as the model tells them
// (simulation::vibration::swings).
QStringList swingingLoads(const QJsonObject& study) {
  QStringList names;
  for (const QJsonValue& value : study.value(QStringLiteral("loads")).toArray()) {
    const QJsonObject load = value.toObject();
    const QString type = str(load, "type");
    if (type == QLatin1String("force") || type == QLatin1String("moment") || type == QLatin1String("remote") ||
        type == QLatin1String("bearing") ||
        (type == QLatin1String("pressure") && !load.value(QStringLiteral("liquid")).isObject())) {
      names << str(load, "name");
    }
  }
  return names;
}

// The choice of an axis for a direction along it, either way: a shaking has
// no sign. Empty for any other.
QString axisOf(const QJsonArray& direction) {
  QString axis;
  for (int k = 0; k < 3; ++k) {
    if (direction.at(k).toDouble() != 0.0) {
      if (!axis.isEmpty()) {
        return QString();
      }
      axis = QString(QLatin1Char("xyz"[k]));
    }
  }
  return axis;
}

QJsonObject vibrationOf(const QJsonObject& results) { return results.value(kVibration).toObject(); }

QJsonObject solvedVibration(const CommandState& state) { return vibrationOf(state.object(kResults)); }

// Whether results are of a random shaking.
bool randomResults(const QJsonObject& vibration) { return vibration.value(QStringLiteral("rms")).isObject(); }

Choices vibrationQuantities(bool random) {
  if (random) {
    return {{QStringLiteral("three_sigma_stress"), choiceText("Three times the RMS stress")},
            {QStringLiteral("three_sigma_displacement"), choiceText("Three times the RMS displacement")},
            {QStringLiteral("three_sigma_acceleration"), choiceText("Three times the RMS acceleration")},
            {QStringLiteral("rms_stress"), choiceText("RMS stress")},
            {QStringLiteral("rms_displacement"), choiceText("RMS displacement")},
            {QStringLiteral("rms_acceleration"), choiceText("RMS acceleration")}};
  }
  return {{QStringLiteral("largest_stress"), choiceText("Largest stress")},
          {QStringLiteral("stress_frequency"), choiceText("Frequency of the largest stress")},
          {QStringLiteral("largest_displacement"), choiceText("Largest displacement")},
          {QStringLiteral("largest_acceleration"), choiceText("Largest acceleration")},
          {QStringLiteral("stress"), choiceText("Stress at the frequency")},
          {QStringLiteral("displacement"), choiceText("Displacement at the frequency")},
          {QStringLiteral("acceleration"), choiceText("Acceleration at the frequency")}};
}

bool offers(const Choices& choices, const QString& key) {
  return std::any_of(choices.begin(), choices.end(), [&key](const auto& choice) { return choice.first == key; });
}

// A choice among those offered now: the panel's, else the first.
QString offered(const Choices& choices, const QString& key) {
  return offers(choices, key) || choices.isEmpty() ? key : choices.first().first;
}

// The frequencies whose shape can be shown: that of the largest stress, the
// peaks' and any other.
Choices shapeChoices(const CommandState& state) {
  Choices choices = {{QString(), choiceText("Largest stress")}};
  choices += simulate::peakChoices(solvedVibration(state).value(QStringLiteral("peaks")).toArray());
  choices.append(qMakePair(kOther, choiceText("Another Frequency")));
  return choices;
}

// What has a curve: the bodies (not under a random shaking) and each probe.
Choices curveOwners(const CommandState& state) {
  Choices choices;
  if (!randomResults(solvedVibration(state))) {
    choices.append(qMakePair(QString(), choiceText("All Bodies")));
  }
  for (const QJsonValue& probe : simulate::shownProbes(state)) {
    const QString name = str(probe.toObject(), "name");
    choices.append(qMakePair(name, name));
  }
  return choices;
}

QString curveOwner(const CommandState& state) { return offered(curveOwners(state), state.choice(kCurveOf)); }

Choices curveQuantities(const CommandState& state) {
  if (randomResults(solvedVibration(state))) {
    return {{QStringLiteral("displacement_density"), choiceText("Displacement density")},
            {QStringLiteral("acceleration_density"), choiceText("Acceleration density")}};
  }
  Choices choices;
  if (curveOwner(state).isEmpty()) {
    choices.append(qMakePair(QStringLiteral("stress"), choiceText("Stress")));
  }
  choices.append(qMakePair(QStringLiteral("displacement"), choiceText("Displacement")));
  choices.append(qMakePair(QStringLiteral("acceleration"), choiceText("Acceleration")));
  return choices;
}

// The panel's choices brought to those offered now, after what they follow
// changed.
void settleChoices(CommandState& state) {
  state.setChoice(kQuantity,
                  offered(vibrationQuantities(randomResults(solvedVibration(state))), state.choice(kQuantity)));
  state.setChoice(kShape, offered(shapeChoices(state), state.choice(kShape)));
  state.setChoice(kCurveOf, curveOwner(state));
  state.setChoice(kCurve, offered(curveQuantities(state), state.choice(kCurve)));
}

QStringList messageLines(const QJsonValue& messages) {
  QStringList lines;
  for (const QJsonValue& value : messages.toArray()) {
    lines << modelMessage(value.toString());
  }
  return lines;
}

// The legend's title of a quantity, with the frequency of one that is at a
// frequency.
QString quantityTitle(const QString& quantity, const QString& frequency) {
  if (quantity == QLatin1String("stress")) {
    return MainWindow::tr("Stress at %1").arg(frequency);
  }
  if (quantity == QLatin1String("displacement")) {
    return MainWindow::tr("Displacement at %1").arg(frequency);
  }
  if (quantity == QLatin1String("acceleration")) {
    return MainWindow::tr("Acceleration at %1").arg(frequency);
  }
  for (const bool random : {false, true}) {
    for (const auto& [key, label] : vibrationQuantities(random)) {
      if (key == quantity) {
        return label;
      }
    }
  }
  return quantity;
}

} // namespace

void MainWindow::registerSimulateVibrationCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kVibration;
  kind.resultsCommand = QStringLiteral("simulate.vibration_results");
  kind.settingsCommand = QStringLiteral("simulate.vibration_shaking");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showVibrationResults(study, display); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const QJsonObject vibration = vibrationOf(answer);
    const QString verdict = str(vibration, "verdict");
    const QJsonValue safety = vibration.value(QStringLiteral("safety_factor"));
    const bool yields = safety.isDouble() && safety.toDouble() < 1.0;
    qInfo().noquote() << QStringLiteral("Vibration solved: %1: %2").arg(study, verdict);
    showStatus(tr("%1 solved: %2.").arg(study, modelMessage(verdict)),
               yields ? NoticeLevel::Warning : NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);
  m_registry->add(vibrationShakingCommand());
  m_registry->add(vibrationDampingCommand());
  m_registry->add(vibrationResultsCommand());
}

QJsonObject MainWindow::vibrationValues(const QString& study) const {
  return m_snapshot.simulationStudy(study).value(kVibration).toObject();
}

bool MainWindow::putVibration(const QString& study, const QJsonObject& values) {
  if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                       {QStringLiteral("name"), study},
                       {kVibration, values}})) {
    qInfo().noquote()
        << QStringLiteral("Vibration values of %1: %2").arg(study, QString::fromUtf8(compactJson(values)));
    return true;
  }
  qInfo().noquote() << QStringLiteral("Vibration study %1 refused: %2").arg(study, logname::text(m_lastError));
  return false;
}

void MainWindow::forgetVibrationDisplay(const QString& study, const QJsonObject& vibration) {
  const auto shown = m_simulationDisplays.find(study);
  if (vibration.isEmpty() || shown == m_simulationDisplays.end() || !shown->contains(QStringLiteral("flow"))) {
    return;
  }
  QJsonObject display = shown->value(QStringLiteral("flow")).toObject();
  // A quantity of the other kind of shaking, or a frequency out of the new
  // range, is no longer there to show.
  if (!offers(vibrationQuantities(randomResults(vibration)), str(display, "quantity"))) {
    display.remove(QStringLiteral("quantity"));
  }
  const double frequency = display.value(kFrequency).toDouble();
  if (randomResults(vibration) || frequency < vibration.value(QStringLiteral("from")).toDouble() ||
      frequency > vibration.value(QStringLiteral("to")).toDouble()) {
    display.remove(kFrequency);
  }
  if (randomResults(vibration)) {
    display.remove(QStringLiteral("scale"));
  }
  shown->insert(QStringLiteral("flow"), display);
}

QString MainWindow::showVibrationResults(const QString& study, const QJsonObject& display) {
  QJsonObject fields;
  for (const char* key : {"quantity", "frequency", "scale", "probes"}) {
    if (display.contains(QLatin1String(key))) {
      fields.insert(QLatin1String(key), display.value(QLatin1String(key)));
    }
  }
  const bool animated = display.value(QStringLiteral("animate")).toBool();
  if (animated) {
    fields.insert(QStringLiteral("motion"), true);
  }
  const QJsonObject field = flowQuery("simulation_field", study, fields);
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(field);
  if (mesh.empty()) {
    stopSimulationAnimation();
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  // The largest value's place is marked, that of the lowest says nothing;
  // neither does a place's frequency.
  const bool marked = mesh.quantity != QLatin1String("stress_frequency");
  mesh.markers.erase(std::remove_if(mesh.markers.begin(), mesh.markers.end(),
                                    [marked](const simulate::ResultsMarker& marker) {
                                      return !marked || (marker.kind != simulate::ResultsMarker::Kind::Highest &&
                                                         marker.kind != simulate::ResultsMarker::Kind::HiddenHighest);
                                    }),
                     mesh.markers.end());
  mesh.showMarkers = marked;
  mesh.title = quantityTitle(mesh.quantity, simulate::frequencyText(field.value(kFrequency).toDouble()));
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors")); // mitcad#6728
  simulate::showInUnits(mesh, simulate::unitsFor(lengthUnit()));
  m_simulationCurrent = mesh.current;
  // Goes on from where it is when another value is shown on the shape.
  const double phase = m_simulationAnimation.empty()
                           ? std::fmod(field.value(kPhase).toDouble() / 360.0 + 1.0, 1.0)
                           : m_simulationAnimationPhase;
  if (animated) {
    // The moving shape's first picture in the still one's place; the still
    // one when nothing moves (mitcad#6728).
    const simulate::ModeAnimation animation =
        simulate::ModeAnimation::phased(field.value(QStringLiteral("motion")).toObject(), mesh);
    setSimulationShown(mesh, animation.empty());
    startSimulationAnimation(animation, phase);
  } else {
    setSimulationShown(mesh);
    stopSimulationAnimation();
  }
  return QString();
}

// ---------------------------------------------------------------------------
// Shaking

CommandDef MainWindow::vibrationShakingCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.vibration_shaking");
  def.name = tr("Shaking");
  def.icon = QStringLiteral("simulate-shaking");
  def.tooltip = tr("Sets what shakes the bodies: their loads, or their supports");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("vibration"), QStringLiteral("shaking"),
                  QStringLiteral("harmonic"),   QStringLiteral("base"),      QStringLiteral("excitation"),
                  QStringLiteral("phase"),      QStringLiteral("random"),    QStringLiteral("spectrum"),
                  QStringLiteral("psd")};
  const auto loads = [](const CommandState& state) { return chosen(state, kShaking, "loads"); };
  const auto supports = [](const CommandState& state) { return chosen(state, kShaking, "supports"); };
  const auto random = [](const CommandState& state) { return chosen(state, kShaking, "random"); };
  const auto moves = [supports](const char* motion) {
    return [supports, motion](const CommandState& state) { return supports(state) && chosen(state, kMotion, motion); };
  };
  // The study's loads that can swing, as the panel read them.
  const auto swinging = [](const CommandState& state) {
    QStringList names;
    for (const QJsonValue& name :
         state.whole().object(QStringLiteral("loads")).value(QStringLiteral("names")).toArray()) {
      names << name.toString();
    }
    return names;
  };
  def.inputs = {
      choiceInput(kShaking, tr("Shaken By"),
                  {{QStringLiteral("loads"), QStringLiteral("Loads")},
                   {QStringLiteral("supports"), QStringLiteral("Supports")},
                   {QStringLiteral("random"), QStringLiteral("Supports at Random")}},
                  QStringLiteral("loads"))
          .withTooltip(tr("Loads that swing, as a motor's; supports that shake, as on a shaker; or transport")),
      noteInput(QStringLiteral("swinging"),
                [swinging](const CommandState& state) {
                  InputNote note;
                  if (swinging(state).isEmpty()) {
                    note.notice = tr("The study has no load that swings: add a force, a pressure or a moment.");
                    note.noticeLevel = NoticeLevel::Warning;
                  } else {
                    note.text = tr("Every load swings between its size and its opposite, all at the same frequency.");
                  }
                  return note;
                },
                nullptr)
          .withVisible(loads),
      listInput(kPhases, tr("Phases"),
                {choiceInput(kLoad, tr("Load"), {}, QString())
                     .withChoices([swinging](const CommandState& row) {
                       Choices choices = {{QString(), choiceText("Choose a load")}};
                       const QStringList names = swinging(row);
                       for (const QString& name : names) {
                         choices.append(qMakePair(name, name));
                       }
                       const QString own = row.choice(kLoad);
                       if (!own.isEmpty() && !names.contains(own)) {
                         choices.append(qMakePair(own, own)); // gone now: Check says so
                       }
                       return choices;
                     })
                     .withTooltip(tr("The load that swings ahead of the others or behind them")),
                 valueInput(kPhase, tr("Ahead By (°)"), ValueKind::Unitless, QStringLiteral("90"))
                     .withTooltip(tr("How far ahead of a load without a phase; two loads of one turning shaft: 90"))},
                tr("Add Phase"), tr("Phase %1"), 0)
          .withVisible([loads, swinging](const CommandState& state) {
            return loads(state) && (swinging(state).size() > 1 || state.rows(kPhases) > 0);
          })
          .withTooltip(tr("Loads that do not swing in step with the others")),
      choiceInput(kDirection, tr("Direction"),
                  {{QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")},
                   {kAlong, QStringLiteral("Along Axis or Edge")}},
                  QStringLiteral("z"))
          .withVisible([loads](const CommandState& state) { return !loads(state); })
          .withTooltip(tr("Where the supports shake to and fro, all together")),
      selectionInput(kAlong, tr("Along"), SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withVisible([loads](const CommandState& state) {
            return !loads(state) && state.choice(kDirection) == kAlong;
          })
          .withActiveWhenShown()
          .withTooltip(tr("A straight edge, an axis, a cylindrical face for its axis or a flat face for its normal")),
      choiceInput(kMotion, tr("Given As"),
                  {{QStringLiteral("acceleration"), QStringLiteral("Acceleration")},
                   {QStringLiteral("displacement"), QStringLiteral("Displacement")},
                   {QStringLiteral("speed"), QStringLiteral("Speed")}},
                  QStringLiteral("acceleration"))
          .withVisible(supports)
          .withTooltip(tr("What stays the same at every frequency of the range")),
      valueInput(QStringLiteral("acceleration"), tr("Acceleration (g)"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withVisible(moves("acceleration"))
          .withTooltip(tr("From the middle to the end of the swing, not from end to end")),
      valueInput(QStringLiteral("displacement"), tr("Displacement"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withStepMinimum(0.0, true)
          .withVisible(moves("displacement"))
          .withTooltip(tr("From the middle to the end of the swing, not from end to end")),
      valueInput(QStringLiteral("speed"), tr("Speed (mm/s)"), ValueKind::Unitless, QStringLiteral("10"))
          .withLabel([this](const CommandState&) {
            return tr("Speed (%1/s)").arg(simulate::unitsFor(lengthUnit()).length.name);
          })
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::length)) // a second in both
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::length))
          .withStepMinimum(0.0, true)
          .withVisible(moves("speed"))
          .withTooltip(tr("The largest speed of the swing")),
      listInput(kSpectrum, tr("Spectrum"),
                {valueInput(kFrequency, tr("Frequency (Hz)"), ValueKind::Unitless, QStringLiteral("2000"))
                     .withStepMinimum(0.0, true)
                     .withTooltip(tr("The points in the order of their frequencies")),
                 valueInput(kDensity, tr("Density (g²/Hz)"), ValueKind::Unitless, QStringLiteral("0.01"))
                     .withStepMinimum(0.0, true)
                     .withTooltip(tr("The acceleration's power spectral density at the frequency"))},
                tr("Add Point"), tr("Point %1"), 2)
          .withVisible(random)
          .withTooltip(tr("The acceleration's power spectrum, straight between its points on logarithmic scales")),
  };
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kVibration; };
  const auto readLoads = [this](CommandState& state) {
    state.setObject(QStringLiteral("loads"),
                    {{QStringLiteral("names"),
                      QJsonArray::fromStringList(swingingLoads(m_snapshot.simulationStudy(simulationStudy())))}});
  };
  def.init = [this, readLoads](CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    readLoads(state);
    const QJsonObject shaking = vibrationValues(study).value(kShaking).toObject();
    const QString type = str(shaking, "type");
    state.setChoice(kShaking, type.isEmpty() ? QStringLiteral("loads") : type);
    const QJsonArray phases = shaking.value(kPhases).toArray();
    state.setRows(kPhases, static_cast<int>(phases.size()));
    for (int row = 0; row < phases.size(); ++row) {
      const QJsonObject phase = phases.at(row).toObject();
      state.setChoice(rowKey(kPhases, row, kLoad), str(phase, "load"));
      state.setText(rowKey(kPhases, row, kPhase), vibrationNumber(phase.value(kPhase).toDouble()));
    }
    const QJsonArray direction = shaking.value(kDirection).toArray();
    if (direction.size() == 3) {
      const QString axis = axisOf(direction);
      state.setChoice(kDirection, axis.isEmpty() ? kAlong : axis);
      state.setObject(kKept, {{kDirection, direction}, {QStringLiteral("choice"), state.choice(kDirection)}});
    }
    const QString motion = str(shaking, "motion");
    if (!motion.isEmpty()) {
      state.setChoice(kMotion, motion);
      const double size = shaking.value(QStringLiteral("size")).toDouble();
      const simulate::QuantityUnit length = simulate::unitsFor(lengthUnit()).length;
      state.setText(motion, motion == QLatin1String("acceleration") ? vibrationNumber(size)
                            : motion == QLatin1String("speed")
                                ? vibrationNumber(simulate::toShown(size, length))
                                : QStringLiteral("%1 %2").arg(vibrationNumber(simulate::toShown(size, length)),
                                                              length.name));
    }
    QJsonArray spectrum = shaking.value(kSpectrum).toArray();
    if (spectrum.isEmpty()) {
      // The same strength from 20 to 2000 Hz, to be changed.
      spectrum = QJsonArray{QJsonArray{20.0, 0.01}, QJsonArray{2000.0, 0.01}};
    }
    state.setRows(kSpectrum, static_cast<int>(spectrum.size()));
    for (int row = 0; row < spectrum.size(); ++row) {
      const QJsonArray point = spectrum.at(row).toArray();
      state.setText(rowKey(kSpectrum, row, kFrequency), vibrationNumber(point.at(0).toDouble()));
      state.setText(rowKey(kSpectrum, row, kDensity), vibrationNumber(point.at(1).toDouble()));
    }
    qInfo().noquote() << QStringLiteral("Vibration shaking panel: %1 %2").arg(study, state.choice(kShaking));
  };
  def.modelChanged = [readLoads](CommandState& state, const CommandContext&) { readLoads(state); };
  // The direction of the panel; empty when it is still to be picked or the
  // pick has none.
  const auto directionOf = [this](const CommandState& state) {
    const QString choice = state.choice(kDirection);
    const QJsonObject kept = state.object(kKept);
    const Selection& picked = state.items(kAlong);
    if (choice == kAlong && !picked.isEmpty()) {
      return airflowPickedDirection(picked.first(), false);
    }
    // As it was, also its sign and length: the results stay those of it.
    if (str(kept, "choice") == choice) {
      return kept.value(kDirection).toArray();
    }
    return choice == QLatin1String("x")   ? QJsonArray{1.0, 0.0, 0.0}
           : choice == QLatin1String("y") ? QJsonArray{0.0, 1.0, 0.0}
           : choice == QLatin1String("z") ? QJsonArray{0.0, 0.0, 1.0}
                                          : QJsonArray();
  };
  def.build = [loads, supports, random, directionOf](const CommandState& state, const CommandContext&) -> Built {
    if (loads(state)) {
      QStringList named;
      for (int i = 0; i < state.rows(kPhases); ++i) {
        const CommandState row = state.row(kPhases, i);
        const QString load = row.choice(kLoad);
        if (load.isEmpty()) {
          return Built::asking(tr("Phase %1: choose the load.").arg(i + 1), rowKey(kPhases, i, kLoad));
        }
        if (named.contains(load)) {
          return Built::failure(tr("Phase %1: this load has a phase already.").arg(i + 1), rowKey(kPhases, i, kLoad));
        }
        if (!numberTyped(row, kPhase)) {
          return Built::failure(tr("Phase %1: give the angle in degrees.").arg(i + 1), rowKey(kPhases, i, kPhase));
        }
        named << load;
      }
      return Built::of(QJsonObject());
    }
    if (directionOf(state).size() != 3) {
      return state.items(kAlong).isEmpty()
                 ? Built::asking(tr("Pick the edge, axis or face the supports shake along."), kAlong)
                 : Built::failure(tr("The picked geometry has no direction: pick a flat or a cylindrical face, a "
                                     "straight or a circular edge, or an axis."),
                                  kAlong);
    }
    if (supports(state)) {
      const QString motion = state.choice(kMotion);
      if (!(state.value(motion) > 0.0)) {
        return Built::failure(tr("The size of the shaking must be above 0."), motion);
      }
    }
    if (random(state)) {
      double last = 0.0;
      for (int i = 0; i < state.rows(kSpectrum); ++i) {
        const CommandState row = state.row(kSpectrum, i);
        if (!(row.value(kFrequency) > last)) {
          return Built::failure(i == 0 ? tr("The spectrum's frequencies must be above 0.")
                                       : tr("Point %1: its frequency must be above the one before it.").arg(i + 1),
                                rowKey(kSpectrum, i, kFrequency));
        }
        if (!(row.value(kDensity) > 0.0)) {
          return Built::failure(tr("Point %1: its density must be above 0.").arg(i + 1),
                                rowKey(kSpectrum, i, kDensity));
        }
        last = row.value(kFrequency);
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, loads, supports, directionOf](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    QJsonObject shaking{{QStringLiteral("type"), state.choice(kShaking)}};
    if (loads(state)) {
      QJsonArray phases;
      for (int i = 0; i < state.rows(kPhases); ++i) {
        const CommandState row = state.row(kPhases, i);
        phases.append(QJsonObject{{kLoad, row.choice(kLoad)}, {kPhase, row.value(kPhase)}});
      }
      shaking.insert(kPhases, phases);
    } else {
      shaking.insert(kDirection, directionOf(state));
      if (supports(state)) {
        const QString motion = state.choice(kMotion);
        double size = state.value(motion);
        if (motion == QLatin1String("speed")) {
          size = simulate::toModel(size, simulate::unitsFor(lengthUnit()).length);
        }
        shaking.insert(kMotion, motion);
        shaking.insert(QStringLiteral("size"), size);
      } else {
        QJsonArray spectrum;
        for (int i = 0; i < state.rows(kSpectrum); ++i) {
          const CommandState row = state.row(kSpectrum, i);
          spectrum.append(QJsonArray{row.value(kFrequency), row.value(kDensity)});
        }
        shaking.insert(kSpectrum, spectrum);
      }
    }
    QJsonObject values = vibrationValues(study);
    values.insert(kShaking, shaking);
    return putVibration(study, values);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Frequencies and Damping

CommandDef MainWindow::vibrationDampingCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.vibration_damping");
  def.name = tr("Frequencies and Damping");
  def.icon = QStringLiteral("simulate-damping");
  def.tooltip = tr("Sets the range of frequencies and how fast a swing dies out by itself");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("vibration"), QStringLiteral("frequency"),
                  QStringLiteral("range"),      QStringLiteral("damping"),   QStringLiteral("critical"),
                  QStringLiteral("resonance"),  QStringLiteral("mode")};
  // A random shaking has its spectrum's range.
  const auto random = [](const CommandState& state) {
    return simulate::shakesAtRandom(state.object(QStringLiteral("values")));
  };
  const auto swept = [random](const CommandState& state) { return !random(state); };
  def.inputs = {
      valueInput(QStringLiteral("from"), tr("Lowest Frequency (Hz)"), ValueKind::Unitless, QStringLiteral("10"))
          .withStepMinimum(0.0, true)
          .withVisible(swept)
          .withTooltip(tr("The lowest frequency of the range")),
      valueInput(QStringLiteral("to"), tr("Highest Frequency (Hz)"), ValueKind::Unitless, QStringLiteral("1000"))
          .withStepMinimum(0.0, true)
          .withVisible(swept)
          .withTooltip(tr("The highest frequency; the solve looks closer around each natural frequency")),
      noteInput(QStringLiteral("range"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonArray spectrum = state.object(QStringLiteral("values"))
                                                  .value(kShaking)
                                                  .toObject()
                                                  .value(kSpectrum)
                                                  .toArray();
                  if (!spectrum.isEmpty()) {
                    note.text = tr("The range is the spectrum's: %1 to %2.")
                                    .arg(simulate::frequencyText(spectrum.first().toArray().at(0).toDouble()),
                                         simulate::frequencyText(spectrum.last().toArray().at(0).toDouble()));
                  }
                  return note;
                },
                nullptr)
          .withVisible(random),
      valueInput(kDamping, tr("Damping (%)"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(0.0, true)
          .withHeading(tr("Damping"))
          .withTooltip(tr("The share of the damping at which the part no longer swings at all (critical damping)")),
      noteInput(QStringLiteral("usual"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = tr("At a natural frequency half the damping doubles the movement and the stress. Take "
                                 "the low end of what is usual when you do not know it.");
                  note.table = simulate::usualDamping(
                      state.object(QStringLiteral("study")).value(QStringLiteral("body_materials")).toArray());
                  return note;
                },
                nullptr),
      listInput(kModes, tr("Own Damping"),
                {valueInput(kMode, tr("Mode"), ValueKind::Unitless, QStringLiteral("1"))
                     .withStepMinimum(1.0)
                     .withRowNote([](const CommandState& row, const CommandContext&) {
                       // Its frequency, once the study is solved.
                       for (const QJsonValue& value :
                            row.whole().object(QStringLiteral("solved")).value(QStringLiteral("modes")).toArray()) {
                         const QJsonObject mode = value.toObject();
                         if (mode.value(kMode).toDouble() == row.value(kMode)) {
                           return simulate::frequencyText(mode.value(kFrequency).toDouble());
                         }
                       }
                       return QString();
                     })
                     .withTooltip(tr("The mode's number; 1 is the lowest natural frequency")),
                 valueInput(kDamping, tr("Damping (%)"), ValueKind::Unitless, QStringLiteral("2"))
                     .withStepMinimum(0.0, true)
                     .withTooltip(tr("This mode's own share of critical damping, as measured"))},
                tr("Add Mode"), tr("Mode Damping %1"), 0)
          .withHeading(tr("Modes with a damping of their own"))
          .withTooltip(tr("Modes whose damping is not that of the others")),
  };
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kVibration; };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const QJsonObject values = vibrationValues(study);
    state.setObject(QStringLiteral("values"), values);
    // Its materials' loss factors stand beside what is usual (mitcad#7998).
    state.setObject(QStringLiteral("study"), m_snapshot.simulationStudy(study));
    state.setObject(QStringLiteral("solved"),
                    vibrationOf(flowQuery("simulation_results", study,
                                          {{QStringLiteral("cache"), simulationCacheFolder()}})));
    for (const char* key : {"from", "to"}) {
      if (values.contains(QLatin1String(key))) {
        state.setText(QLatin1String(key), vibrationNumber(values.value(QLatin1String(key)).toDouble()));
      }
    }
    if (values.contains(kDamping)) {
      state.setText(kDamping, vibrationNumber(100.0 * values.value(kDamping).toDouble()));
    }
    const QJsonArray modes = values.value(kModes).toArray();
    state.setRows(kModes, static_cast<int>(modes.size()));
    for (int row = 0; row < modes.size(); ++row) {
      const QJsonObject mode = modes.at(row).toObject();
      state.setText(rowKey(kModes, row, kMode), vibrationNumber(mode.value(kMode).toDouble()));
      state.setText(rowKey(kModes, row, kDamping), vibrationNumber(100.0 * mode.value(kDamping).toDouble()));
    }
    qInfo().noquote() << QStringLiteral("Vibration damping panel: %1, %2 modes of their own")
                             .arg(study)
                             .arg(modes.size());
  };
  def.build = [swept](const CommandState& state, const CommandContext&) -> Built {
    if (swept(state)) {
      if (!(state.value(QStringLiteral("from")) > 0.0)) {
        return Built::failure(tr("The lowest frequency must be above 0."), QStringLiteral("from"));
      }
      if (!(state.value(QStringLiteral("to")) > state.value(QStringLiteral("from")))) {
        return Built::failure(tr("The highest frequency must be above the lowest."), QStringLiteral("to"));
      }
    }
    const auto damped = [](double percent) { return percent >= 0.01 && percent <= 50.0; };
    if (!damped(state.value(kDamping))) {
      return Built::failure(tr("The damping must be from 0.01 to 50 %."), kDamping);
    }
    QVector<double> named;
    for (int i = 0; i < state.rows(kModes); ++i) {
      const CommandState row = state.row(kModes, i);
      const double mode = row.value(kMode);
      if (!(mode >= 1.0) || mode != std::floor(mode) || mode > 1e6) {
        return Built::failure(tr("Mode Damping %1: the modes are counted 1, 2, 3 from the lowest.").arg(i + 1),
                              rowKey(kModes, i, kMode));
      }
      if (named.contains(mode)) {
        return Built::failure(tr("Mode Damping %1: this mode has a damping already.").arg(i + 1),
                              rowKey(kModes, i, kMode));
      }
      if (!damped(row.value(kDamping))) {
        return Built::failure(tr("Mode Damping %1: the damping must be from 0.01 to 50 %.").arg(i + 1),
                              rowKey(kModes, i, kDamping));
      }
      named.append(mode);
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, swept](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    QJsonObject values = vibrationValues(study);
    if (swept(state)) {
      values.insert(QStringLiteral("from"), state.value(QStringLiteral("from")));
      values.insert(QStringLiteral("to"), state.value(QStringLiteral("to")));
    }
    values.insert(kDamping, state.value(kDamping) / 100.0);
    QJsonArray modes;
    for (int i = 0; i < state.rows(kModes); ++i) {
      const CommandState row = state.row(kModes, i);
      modes.append(QJsonObject{{kMode, static_cast<qint64>(std::llround(row.value(kMode)))},
                               {kDamping, row.value(kDamping) / 100.0}});
    }
    values.insert(kModes, modes);
    return putVibration(study, values);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Vibration Results

CommandDef MainWindow::vibrationResultsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.vibration_results");
  def.name = tr("Vibration Results");
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = tr("Shows how strongly the bodies shake and how large their stress gets");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("vibration"),    QStringLiteral("results"),
                  QStringLiteral("resonance"),  QStringLiteral("response"),     QStringLiteral("curve"),
                  QStringLiteral("stress"),     QStringLiteral("acceleration"), QStringLiteral("animate")};
  const auto swept = [](const CommandState& state) { return !randomResults(solvedVibration(state)); };
  const auto outOfDate = [](const CommandState& state) {
    const QJsonObject answer = state.object(kResults);
    return answer.value(QStringLiteral("solved")).toBool() && !answer.value(QStringLiteral("current")).toBool();
  };
  // A probe's part of the results, asked once for each place.
  struct Asked {
    QJsonArray at;
    QJsonObject answer;
  };
  const auto asked = std::make_shared<Asked>();
  // What the curve and its peaks are read from: the bodies' largest values,
  // or a probe's.
  const auto owner = [this, asked](const CommandState& state) -> QJsonObject {
    const QString name = curveOwner(state);
    if (name.isEmpty()) {
      return solvedVibration(state);
    }
    for (const QJsonValue& value : simulate::shownProbes(state)) {
      if (str(value.toObject(), "name") != name) {
        continue;
      }
      const QJsonArray at = value.toObject().value(QStringLiteral("at")).toArray();
      if (asked->at != at || asked->answer.isEmpty()) {
        asked->at = at;
        asked->answer = flowQuery("simulation_results", simulationStudy(), {{QStringLiteral("at"), at}})
                            .value(QStringLiteral("probe"))
                            .toObject();
      }
      return vibrationOf(asked->answer);
    }
    return QJsonObject();
  };
  // The frequency of the shape; none: that of the largest stress.
  const auto shapeFrequency = [](const CommandState& state) -> QJsonValue {
    const QString chosenShape = offered(shapeChoices(state), state.choice(kShape));
    if (chosenShape == kOther) {
      return state.value(kFrequency);
    }
    if (chosenShape.isEmpty()) {
      return QJsonValue();
    }
    return solvedVibration(state)
        .value(QStringLiteral("peaks"))
        .toArray()
        .at(chosenShape.toInt())
        .toObject()
        .value(kFrequency);
  };
  const auto settle = [](CommandState& state, const CommandContext&) { settleChoices(state); };
  def.inputs = {
      choiceInput(kQuantity, tr("Quantity"), {}, QString())
          .withChoices([](const CommandState& state) {
            return vibrationQuantities(randomResults(solvedVibration(state)));
          })
          .withTooltip(tr("What the bodies' colors show")),
      simulationColorScaleInput(),
      choiceInput(kShape, tr("Shape At"), {}, QString())
          .withChoices(shapeChoices)
          .withVisible(swept)
          .withTooltip(tr("The frequency whose shape is drawn, and of the values at the frequency")),
      valueInput(kFrequency, tr("Frequency (Hz)"), ValueKind::Unitless, QStringLiteral("100"))
          .withVisible([swept](const CommandState& state) { return swept(state) && state.choice(kShape) == kOther; })
          .withStepMinimum(0.0, true)
          .withTooltip(tr("A frequency within the range that was solved")),
      choiceInput(QStringLiteral("deformation"), tr("Deformation"),
                  {{QStringLiteral("auto"), QStringLiteral("Exaggerated")},
                   {QStringLiteral("actual"), QStringLiteral("Actual")}},
                  QStringLiteral("auto"))
          .withVisible(swept)
          .withTooltip(tr("How the shape is drawn: scaled up to be seen, or as large as it is")),
      checkInput(QStringLiteral("animate"), tr("Animate"))
          .withVisible(swept)
          .withTooltip(tr("Plays the swing at the frequency, each place with its own phase, slowed down")),
      noteInput(QStringLiteral("stale"),
                [this](const CommandState&) {
                  InputNote note;
                  const bool solving = m_simulationSolve && m_simulationSolveStudy == simulationStudy();
                  note.notice = solving ? tr("The design changed: solving it again.")
                                        : tr("The design changed since these results were solved.");
                  note.noticeLevel = solving ? NoticeLevel::Information : NoticeLevel::Warning;
                  if (!solving) {
                    note.actions = {tr("Solve")};
                  }
                  return note;
                },
                [this](int, const CommandState&, const CommandContext&) {
                  runSimulationAction(QStringLiteral("solve"), simulationStudy());
                })
          .withVisible(outOfDate),
      noteInput(QStringLiteral("verdict"),
                [](const CommandState& state) {
                  InputNote note;
                  const QString verdict = modelMessage(str(solvedVibration(state), "verdict"));
                  if (!verdict.isEmpty()) {
                    note.text = tr("%1.").arg(verdict);
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("warnings"),
                [](const CommandState& state) {
                  InputNote note;
                  note.notice = messageLines(state.object(kResults).value(QStringLiteral("warnings")))
                                    .join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("numbers"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::vibrationNumbers(solvedVibration(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withHeading(tr("Largest values")),
      noteInput(QStringLiteral("bodies"),
                [this](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::vibrationBodies(solvedVibration(state), simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr),
      // Probes picked on the bodies, as in Results (mitcad#3881): each click
      // adds one, whose curve is then shown; OK keeps them with the study.
      selectionInput(QStringLiteral("probe"), tr("Probes"), SelectKind::Face, 0, 1)
          .withHeading(tr("Curve over the frequencies"))
          .withTooltip(tr("Click the bodies where the movement is to be read: each click adds a probe"))
          .withActiveWhenShown()
          .withOnPick([this](const SelectionItem& item, CommandState& state, const CommandContext&) {
            const QJsonArray at = simulationProbeAt(item);
            if (at.isEmpty()) {
              return;
            }
            QJsonObject probes = state.object(kProbes);
            const QString name = simulate::nextProbeName(probes);
            QJsonArray picked = probes.value(QStringLiteral("picked")).toArray();
            picked.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("at"), at}});
            probes.insert(QStringLiteral("picked"), picked);
            state.setObject(kProbes, probes);
            state.setChoice(kCurveOf, name);
            settleChoices(state);
            qInfo().noquote() << QStringLiteral("Simulation probe picked: %1 at %2")
                                     .arg(name, QString::fromUtf8(QJsonDocument(at).toJson(QJsonDocument::Compact)));
          })
          .withItemsText([](const Selection&, const CommandState& state, const CommandContext&) {
            return MainWindow::tr("%n probe(s)", nullptr, static_cast<int>(simulate::shownProbes(state).size()));
          }),
      checkInput(QStringLiteral("clear_probes"), tr("Clear Probes"))
          .withTooltip(tr("Takes the probes the study keeps off it"))
          .withVisible([](const CommandState& state) {
            return !state.object(kProbes).value(QStringLiteral("kept")).toArray().isEmpty();
          })
          .withOnChange(settle),
      choiceInput(kCurveOf, tr("Curve Of"), {}, QString())
          .withChoices(curveOwners)
          .withOnChange(settle)
          .withVisible([](const CommandState& state) { return curveOwners(state).size() > 1; })
          .withTooltip(tr("The largest values of all bodies, or a probe's own")),
      choiceInput(kCurve, tr("Chart"), {}, QString())
          .withChoices(curveQuantities)
          .withVisible([](const CommandState& state) { return !curveOwners(state).isEmpty(); })
          .withTooltip(tr("The value drawn over the frequencies, a ring at each peak with its mode")),
      noteInput(QStringLiteral("response"),
                [this, owner](const CommandState& state) {
                  InputNote note;
                  if (curveOwners(state).isEmpty()) {
                    note.text = tr("Click a point on the bodies to see how it shakes at each frequency.");
                    return note;
                  }
                  const QJsonObject own = owner(state);
                  note.chart = simulate::responseChart(
                      own.value(kCurve).toObject(), offered(curveQuantities(state), state.choice(kCurve)),
                      own.value(QStringLiteral("peaks")).toArray(), simulate::unitsFor(lengthUnit()));
                  if (note.chart.isEmpty()) {
                    note.text = curveOwner(state).isEmpty()
                                    ? tr("The bodies do not move.")
                                    : tr("%1 does not move, or is outside the bodies.").arg(curveOwner(state));
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("peaks"),
                [this, owner](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::peakTable(owner(state).value(QStringLiteral("peaks")).toArray(),
                                                   simulate::unitsFor(lengthUnit()));
                  return note;
                },
                nullptr)
          .withVisible(swept),
      noteInput(QStringLiteral("limits"),
                [](const CommandState& state) {
                  InputNote note;
                  note.text = messageLines(solvedVibration(state).value(QStringLiteral("limits")))
                                  .join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withHeading(tr("What the analysis leaves out")),
  };
  const auto fill = [this, asked](CommandState& state, bool opening) {
    *asked = Asked();
    const QString study = simulationStudy();
    // Read from the results folder when the session has none (mitcad#5924).
    const QJsonObject answer =
        flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    state.setObject(kResults, answer);
    if (opening) {
      state.setObject(kProbes, {{QStringLiteral("kept"),
                                 m_snapshot.simulationStudy(study).value(kProbes).toArray()},
                                {QStringLiteral("picked"), QJsonArray()}});
      // What the study showed last.
      const QJsonObject last = m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
      state.setChoice(kQuantity, str(last, "quantity"));
      state.setChoice(QStringLiteral("colors"),
                      simulate::colorScaleKey(simulate::colorScaleOf(str(last, "colors"))));
      if (last.contains(QStringLiteral("scale"))) {
        state.setChoice(QStringLiteral("deformation"), QStringLiteral("actual"));
      }
      if (last.value(kFrequency).isDouble()) {
        const double frequency = last.value(kFrequency).toDouble();
        const QJsonArray peaks = vibrationOf(answer).value(QStringLiteral("peaks")).toArray();
        state.setChoice(kShape, kOther);
        state.setText(kFrequency, vibrationNumber(frequency));
        for (int i = 0; i < peaks.size(); ++i) {
          if (peaks.at(i).toObject().value(kFrequency).toDouble() == frequency) {
            state.setChoice(kShape, QString::number(i));
          }
        }
      }
    }
    settleChoices(state);
    const bool solved = answer.value(QStringLiteral("solved")).toBool();
    qInfo().noquote() << QStringLiteral("Simulation results panel: %1, %2")
                             .arg(study, !solved ? QStringLiteral("not solved")
                                         : answer.value(QStringLiteral("current")).toBool()
                                             ? QStringLiteral("solved")
                                             : QStringLiteral("out of date"));
    if (solved) {
      qInfo().noquote()
          << QStringLiteral("Vibration verdict of %1: %2").arg(study, str(vibrationOf(answer), "verdict"));
    }
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state, true); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) { fill(state, false); };
  def.build = [this, swept, shapeFrequency](const CommandState& state, const CommandContext&) -> Built {
    if (!state.object(kResults).value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    const QJsonObject vibration = solvedVibration(state);
    QJsonObject display{
        {kQuantity, offered(vibrationQuantities(randomResults(vibration)), state.choice(kQuantity))},
        {QStringLiteral("colors"), state.choice(QStringLiteral("colors"))},
        {kProbes, simulate::shownProbes(state)}};
    if (swept(state)) {
      const QJsonValue frequency = shapeFrequency(state);
      if (!frequency.isNull()) {
        const double from = vibration.value(QStringLiteral("from")).toDouble();
        const double to = vibration.value(QStringLiteral("to")).toDouble();
        if (!(frequency.toDouble() >= from && frequency.toDouble() <= to)) {
          return Built::failure(tr("Choose a frequency from %1 to %2, the range that was solved.")
                                    .arg(simulate::frequencyText(from), simulate::frequencyText(to)),
                                kFrequency);
        }
        display.insert(kFrequency, frequency);
      }
      if (state.choice(QStringLiteral("deformation")) == QLatin1String("actual")) {
        display.insert(QStringLiteral("scale"), 1.0);
      }
      if (state.checked(QStringLiteral("animate"))) {
        display.insert(QStringLiteral("animate"), true);
      }
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()}, {QStringLiteral("flow"), display}});
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    const QString study = str(field, "study");
    const QJsonObject display = field.value(QStringLiteral("flow")).toObject();
    // What the study's eye and its tab show again: the shape at rest in its
    // phase, with the probes the study keeps then.
    QJsonObject kept = display;
    kept.remove(QStringLiteral("animate"));
    kept.remove(kProbes);
    m_simulationDisplays.insert(study, {{QStringLiteral("study"), study}, {QStringLiteral("flow"), kept}});
    return showVibrationResults(study, display);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    if (m_simulationShown.empty()) {
      return false;
    }
    if (!keepSimulationProbes(state)) {
      return false;
    }
    m_simulationKept = true;
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Results");
    }
    qInfo().noquote() << QStringLiteral("Simulation results kept in the view: %1").arg(m_simulationShown.study);
    return true;
  };
  return def;
}

} // namespace mitcad
