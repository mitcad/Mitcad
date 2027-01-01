// SPDX-License-Identifier: MIT
// Modal and buckling studies in the Simulate workspace (mitcad#3276; app/COMMANDS.md
// "The Simulate workspace"; core/model-api/src/reference/simulation.md "Simulation studies"):
// Study Settings, whose OK runs edit_simulation_study with the current
// study's eigen settings (how many modes, a frequency range, the load case
// that prestresses or buckles it), and the Results panel's Animate: the
// mode shape shown moved back and forth between its undeformed and its
// deformed places (simulate/ModeShapes.hpp), each frame through the
// results overlay.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "ModeShapes.hpp"
#include "SimulationResults.hpp"

#include <cmath>
#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

QString settingNumber(double value) { return QString::number(value, 'g', 12); }

QString studyKind(const QJsonObject& study) { return study.value(QStringLiteral("kind")).toString(); }

bool isModalStudy(const CommandState& state) { return studyKind(state.object(QStringLiteral("study"))) == QStringLiteral("modal"); }

// A value input's text typed and a finite number.
bool typed(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// The load case choice's key for none: no prestress (modal), every load
// (buckling without load cases).
const QString kNoCase = QStringLiteral("none");

} // namespace

CommandDef MainWindow::simulationSettingsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.study_settings");
  def.name = tr("Study Settings");
  def.icon = QStringLiteral("settings");
  def.tooltip = tr("Sets the modes and the load case of the current modal or buckling study");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("modal"),     QStringLiteral("frequency"),
                  QStringLiteral("vibration"),  QStringLiteral("buckling"),  QStringLiteral("modes"),
                  QStringLiteral("prestress"),  QStringLiteral("eigenvalue")};
  def.inputs = {
      valueInput(QStringLiteral("modes"), tr("Modes"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState& state, const CommandContext&) {
            return isModalStudy(state) ? QStringLiteral("8") : QStringLiteral("4");
          })
          .withTooltip(tr("How many of the lowest modes or load multipliers it computes")),
      valueInput(QStringLiteral("max_frequency"), tr("Highest Frequency (Hz)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("None"); })
          .withTooltip(tr("Every mode up to this frequency instead of a number of modes"))
          .withVisible(isModalStudy),
      valueInput(QStringLiteral("min_frequency"), tr("Lowest Frequency (Hz)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("0"); })
          .withTooltip(tr("The lowest frequency of the range"))
          .withVisible(isModalStudy),
      choiceInput(QStringLiteral("load_case"), tr("Load Case"), {}, kNoCase)
          .withChoices([](const CommandState& state) {
            const QJsonObject study = state.object(QStringLiteral("study"));
            const QJsonArray cases = study.value(QStringLiteral("load_cases")).toArray();
            QVector<QPair<QString, QString>> choices;
            if (isModalStudy(state)) {
              choices.append(qMakePair(kNoCase, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "No prestress"))));
            } else if (cases.isEmpty()) {
              choices.append(qMakePair(kNoCase, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Every load"))));
            }
            for (const QJsonValue& value : cases) {
              const QString name = str(value.toObject(), "name");
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withTooltip(tr("Modal: the loads that prestress it; buckling: the loads that buckle it")),
  };
  def.enabled = [this] {
    const QString kind = studyKind(m_snapshot.simulationStudy(simulationStudy()));
    return kind == QStringLiteral("modal") || kind == QStringLiteral("buckling");
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    state.setObject(QStringLiteral("study"), study);
    const QJsonObject eigen = study.value(QStringLiteral("eigen")).toObject();
    for (const char* key : {"modes", "max_frequency", "min_frequency"}) {
      const QString id = QString::fromLatin1(key);
      if (eigen.contains(id)) {
        state.setText(id, settingNumber(eigen.value(id).toDouble()));
      }
    }
    QString chosen = str(eigen, "load_case");
    const QJsonArray cases = study.value(QStringLiteral("load_cases")).toArray();
    if (chosen.isEmpty()) {
      // A buckling study without a case named buckles under its first.
      chosen = studyKind(study) == QStringLiteral("buckling") && !cases.isEmpty()
                   ? str(cases.first().toObject(), "name")
                   : kNoCase;
    }
    state.setChoice(QStringLiteral("load_case"), chosen);
    qInfo().noquote() << QStringLiteral("Simulation settings panel: %1 %2").arg(str(study, "name"), studyKind(study));
  };
  def.build = [](const CommandState&, const CommandContext&) -> Built { return Built::of(QJsonObject()); };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    QJsonObject eigen;
    if (typed(state, QStringLiteral("modes"))) {
      eigen.insert(QStringLiteral("modes"), static_cast<qint64>(std::llround(state.value(QStringLiteral("modes")))));
    }
    if (isModalStudy(state) && typed(state, QStringLiteral("max_frequency"))) {
      eigen.insert(QStringLiteral("max_frequency"), state.value(QStringLiteral("max_frequency")));
      if (typed(state, QStringLiteral("min_frequency"))) {
        eigen.insert(QStringLiteral("min_frequency"), state.value(QStringLiteral("min_frequency")));
      }
    }
    const QString loadCase = state.choice(QStringLiteral("load_case"));
    if (!loadCase.isEmpty() && loadCase != kNoCase) {
      eigen.insert(QStringLiteral("load_case"), loadCase);
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                        {QStringLiteral("name"), study},
                        {QStringLiteral("eigen"), eigen}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation settings of %1: %2").arg(study, QString::fromUtf8(compactJson(eigen)));
    return true;
  };
  return def;
}

void MainWindow::stopSimulationAnimation() {
  if (m_simulationAnimationTimer != nullptr) {
    m_simulationAnimationTimer->stop();
  }
  const bool running = !m_simulationAnimation.empty();
  m_simulationAnimation = simulate::ModeAnimation();
  if (running) {
    qInfo().noquote() << QStringLiteral("Simulation animation: stopped");
  }
}

void MainWindow::animateSimulationMode(const QJsonObject& field, bool swing) {
  const bool starts = !field.isEmpty() && !m_simulationShown.empty() && m_simulationShown.scale > 0.0;
  const bool running = !m_simulationAnimation.empty();
  if (starts) {
    // Another shape takes over: nothing stopped, for the log.
    m_simulationAnimation = simulate::ModeAnimation();
  }
  stopSimulationAnimation();
  if (!starts) {
    return;
  }
  // The same mesh undeformed: the animation mixes the two.
  QJsonObject rest = field;
  rest.remove(QStringLiteral("path")); // the shown picture has it, and where it is at rest (mitcad#8145)
  rest.insert(QStringLiteral("query"), QStringLiteral("simulation_field"));
  rest.insert(QStringLiteral("scale"), 0.0);
  QJsonObject answer;
  try {
    answer = query(rest).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation animation not started: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  // From the deformed shape, or on from where it moved before the panel's
  // change (mitcad#6728).
  const double phase = running ? m_simulationAnimationPhase : swing ? 0.25 : 0.5;
  startSimulationAnimation(simulate::ModeAnimation(simulate::ResultsMesh::of(answer), m_simulationShown, swing), phase);
}

void MainWindow::startSimulationAnimation(const simulate::ModeAnimation& animation, double phase) {
  if (m_simulationAnimationTimer != nullptr) {
    m_simulationAnimationTimer->stop();
  }
  m_simulationAnimation = animation;
  if (m_simulationAnimation.empty()) {
    return;
  }
  if (m_simulationAnimationTimer == nullptr) {
    m_simulationAnimationTimer = new QTimer(this);
    m_simulationAnimationTimer->setInterval(40);
    connect(m_simulationAnimationTimer, &QTimer::timeout, this, [this] {
      if (m_simulationAnimation.empty()) {
        m_simulationAnimationTimer->stop();
        return;
      }
      // A full swing in two seconds.
      m_simulationAnimationPhase = std::fmod(m_simulationAnimationPhase + 0.02, 1.0);
      m_viewer->noteModelMoves();
      m_viewer->setSimulationResults(m_simulationAnimation.frame(m_simulationAnimationPhase));
    });
  }
  // Its first picture at once, so that the still one with its marks is never
  // seen between (mitcad#6728).
  m_simulationAnimationPhase = phase;
  qInfo().noquote() << m_simulationAnimation.log();
  m_viewer->setSimulationResults(m_simulationAnimation.frame(m_simulationAnimationPhase));
  m_simulationAnimationTimer->start();
}

} // namespace mitcad
