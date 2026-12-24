// SPDX-License-Identifier: MIT
// A study's mesh before its solve in the Simulate workspace (mitcad#6149;
// app/COMMANDS.md "The Simulate workspace: load cases, forces by geometry,
// reactions and the mesh before the solve"): Generate Mesh makes the current
// study's mesh on a worker thread, with its progress in the status line and
// Cancel Solve, and opens Show Mesh on it; Solve uses it while nothing it
// depends on has changed. Mesh Settings' estimate counts the elements the
// typed sizes give, and says when the solve would not fit in memory: counted
// on a worker thread too, the panel never waits for it, and only the sizes
// typed last are answered.
#include "../MainWindow.hpp"

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>
#include <optional>
#include <utility>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kMeshSettings = QStringLiteral("simulate.mesh_settings");

// How long the sizes stay as they are before they are counted (ms): not at
// every key while a number is typed.
constexpr int kEstimateDelay = 300;

// A count as an estimate is read: two digits that count.
QString aboutCount(double count) {
  if (!(count > 0.0)) {
    return QStringLiteral("0");
  }
  const double step = std::pow(10.0, std::max(0.0, std::floor(std::log10(count)) - 1.0));
  return QLocale().toString(std::round(count / step) * step, 'f', 0);
}

QString gigabytes(double bytes) {
  const double size = bytes / (1024.0 * 1024.0 * 1024.0);
  return QLocale().toString(size, 'f', size < 10.0 ? 1 : 0);
}

} // namespace

// A meshing that runs: its study, the job prepared on the document's thread,
// and what the worker brought back.
struct MainWindow::SimulationMeshRun {
  QString study;
  std::optional<rust::Box<SimulationMeshing>> prepared;
  QByteArray answer;
  QString error;
};

// Mesh Settings' estimate: the request asked last, the one being counted,
// and the last answer with the request it is of.
struct MainWindow::SimulationMeshEstimateRun {
  QByteArray asked;
  bool running = false;
  QByteArray answered;
  QJsonObject answer; // empty with `refused`: why there is none
  QString refused;
};

void MainWindow::registerSimulateMeshCommands() {
  CommandDef def;
  def.id = QStringLiteral("simulate.generate_mesh");
  def.name = tr("Generate Mesh");
  def.icon = QStringLiteral("simulate-generate-mesh");
  def.tooltip = tr("Meshes the current study's bodies without solving, and shows the mesh");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("mesh"), QStringLiteral("element"),
                  QStringLiteral("generate"), QStringLiteral("preview")};
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.run = [this] { generateSimulationMesh(simulationStudy()); };
  m_registry->add(def);
}

void MainWindow::generateSimulationMesh(const QString& study) {
  if (study.isEmpty() || m_simulationMeshing) {
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this, study] { generateSimulationMesh(study); });
    return;
  }
  auto run = std::make_shared<SimulationMeshRun>();
  run->study = study;
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("mesh_simulation_study")},
                            {QStringLiteral("name"), study}};
  try {
    run->prepared.emplace(idleDocument().prepare_simulation_mesh(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation mesh of %1 refused: %2").arg(study, modelText(e));
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  m_simulationMeshing = run;
  updateActions();
  qInfo().noquote() << QStringLiteral("Simulation mesh of %1 started").arg(study);
  showStatus(tr("Meshing %1…").arg(study), NoticeLevel::Progress);
  auto* timer = new QTimer(this);
  timer->setInterval(250);
  connect(timer, &QTimer::timeout, this, [this, run] {
    const int percent = qRound((*run->prepared)->progress() * 100.0);
    showStatus(tr("Meshing %1: %2%").arg(run->study).arg(percent), NoticeLevel::Progress);
  });
  QThread* thread = QThread::create([run] {
    try {
      const rust::String answer = (*run->prepared)->run();
      run->answer = QByteArray(answer.data(), static_cast<qsizetype>(answer.size()));
    } catch (const std::exception& e) {
      run->error = modelText(e);
    }
  });
  thread->setObjectName(QStringLiteral("simulation mesh"));
  connect(thread, &QThread::finished, this, [this, run, thread, timer] {
    timer->stop();
    timer->deleteLater();
    thread->deleteLater();
    m_simulationMeshing.reset();
    m_simulationMeshedKnown.clear(); // Show Mesh has something to show now
    updateActions();
    if (!run->error.isEmpty()) {
      const bool cancelled = run->error.endsWith(QStringLiteral("the analysis was cancelled"));
      qInfo().noquote() << QStringLiteral("Simulation mesh of %1 stopped: %2").arg(run->study, run->error);
      showStatus(cancelled ? tr("Meshing %1 was canceled.").arg(run->study) : userText(run->error),
                 cancelled ? NoticeLevel::Information : NoticeLevel::Error);
      return;
    }
    const QJsonObject answer = QJsonDocument::fromJson(run->answer).object();
    const qint64 elements = answer.value(QStringLiteral("elements")).toInteger();
    qInfo().noquote() << QStringLiteral("Simulation mesh of %1: %2 elements, %3")
                             .arg(run->study)
                             .arg(elements)
                             .arg(answer.value(QStringLiteral("from_cache")).toBool() ? QStringLiteral("as it was")
                                                                                     : QStringLiteral("meshed"));
    showStatus(tr("%1 is meshed: %2 elements. Solve uses this mesh.").arg(run->study, QLocale().toString(elements)),
               NoticeLevel::Success);
    // Shown at once, unless the user went on to something else meanwhile.
    if (m_mode == Mode::Idle && !m_session && run->study == simulationStudy()) {
      if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.show_mesh"))) {
        startFeatureCommand(*def, QString(), QJsonObject());
      }
    }
  });
  timer->start();
  thread->start();
}

bool MainWindow::cancelSimulationMeshing() {
  if (!m_simulationMeshing) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Simulation mesh of %1 cancelling").arg(m_simulationMeshing->study);
  (*m_simulationMeshing->prepared)->cancel();
  return true;
}

bool MainWindow::simulationTabStudyMeshed() {
  const QString study = simulationStudy();
  if (study.isEmpty()) {
    return false;
  }
  const auto known = m_simulationMeshedKnown.constFind(study);
  if (known != m_simulationMeshedKnown.cend()) {
    return known.value();
  }
  bool meshed = simulationTabStudySolved();
  if (!meshed) {
    try {
      meshed = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_mesh")},
                            {QStringLiteral("study"), study},
                            {QStringLiteral("brief"), true}})
                   .value(QStringLiteral("meshed"))
                   .toBool();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation mesh of %1 not read: %2").arg(study, errorText(e));
    }
  }
  m_simulationMeshedKnown.insert(study, meshed);
  return meshed;
}

// ---------------------------------------------------------------------------
// Mesh Settings' estimate

void MainWindow::askSimulationMeshEstimate(const QString& study, const QJsonObject& mesh) {
  if (!m_simulationMeshEstimate) {
    m_simulationMeshEstimate = std::make_shared<SimulationMeshEstimateRun>();
  }
  const QByteArray asked = compactJson(
      QJsonObject{{QStringLiteral("study"), study}, {QStringLiteral("mesh"), mesh}});
  if (asked == m_simulationMeshEstimate->asked) {
    return;
  }
  m_simulationMeshEstimate->asked = asked;
  if (!m_simulationMeshEstimate->running) {
    TestSync::singleShot(kEstimateDelay, this, [this, asked] {
      // Typed on meanwhile: that request's own timer counts it.
      if (m_simulationMeshEstimate && m_simulationMeshEstimate->asked == asked) {
        countSimulationMesh();
      }
    });
  }
}

void MainWindow::dropSimulationMeshEstimate() {
  // A count that runs ends by itself, and its answer is nobody's.
  m_simulationMeshEstimate.reset();
}

void MainWindow::countSimulationMesh() {
  const std::shared_ptr<SimulationMeshEstimateRun> run = m_simulationMeshEstimate;
  if (!run || run->running || run->asked == run->answered) {
    return;
  }
  if (modelBusy()) {
    m_documentSession->whenIdle(this, [this] { countSimulationMesh(); });
    return;
  }
  const QByteArray asked = run->asked;
  const auto done = [this, run, asked](const QJsonObject& answer, const QString& refused) {
    run->running = false;
    run->answered = asked;
    run->answer = answer;
    run->refused = refused;
    if (run != m_simulationMeshEstimate) {
      return; // the panel was closed
    }
    if (run->asked != asked) {
      countSimulationMesh(); // other sizes were typed meanwhile
      return;
    }
    qInfo().noquote() << (refused.isEmpty()
                              ? QStringLiteral("Simulation mesh estimate of %1: %2 elements, %3")
                                    .arg(str(answer, "study"))
                                    .arg(answer.value(QStringLiteral("elements")).toInteger())
                                    .arg(answer.value(QStringLiteral("fits")).toBool() ? QStringLiteral("fits")
                                                                                       : QStringLiteral("too large"))
                              : QStringLiteral("Simulation mesh estimate refused: %1").arg(refused));
    if (m_session && m_session->def().id == kMeshSettings) {
      m_session->refreshInputs();
    }
  };
  struct Count {
    std::optional<rust::Box<SimulationMeshEstimate>> prepared;
    QByteArray answer;
    QString error;
  };
  auto count = std::make_shared<Count>();
  try {
    count->prepared.emplace(idleDocument().prepare_simulation_mesh_estimate(rustStr(asked)));
  } catch (const std::exception& e) {
    done(QJsonObject(), errorText(e));
    return;
  }
  run->running = true;
  QThread* thread = QThread::create([count] {
    try {
      const rust::String answer = (*count->prepared)->run();
      count->answer = QByteArray(answer.data(), static_cast<qsizetype>(answer.size()));
    } catch (const std::exception& e) {
      count->error = modelText(e);
    }
  });
  thread->setObjectName(QStringLiteral("simulation mesh estimate"));
  connect(thread, &QThread::finished, this, [thread, count, done] {
    thread->deleteLater();
    done(QJsonDocument::fromJson(count->answer).object(), count->error.isEmpty() ? QString() : userText(count->error));
  });
  thread->start();
}

InputDef MainWindow::simulationMeshEstimateInput() {
  return noteInput(
             QStringLiteral("estimate"),
             [this](const CommandState& state) {
               InputNote note;
               const std::shared_ptr<SimulationMeshEstimateRun> run = m_simulationMeshEstimate;
               if (!run || run->asked.isEmpty()) {
                 return note;
               }
               if (run->asked != run->answered) {
                 note.text = tr("Estimating the number of elements…");
                 return note;
               }
               if (!run->refused.isEmpty()) {
                 note.text = tr("The number of elements could not be estimated: %1").arg(run->refused);
                 return note;
               }
               const QJsonObject& answer = run->answer;
               QStringList lines;
               const double elements = answer.value(QStringLiteral("elements")).toDouble();
               if (elements > 0.0) {
                 const QString count = aboutCount(elements);
                 const bool least = answer.value(QStringLiteral("at_least")).toBool();
                 lines << (state.checked(QStringLiteral("converge"))
                               ? (least ? tr("More than %1 elements in the first mesh").arg(count)
                                        : tr("About %1 elements in the first mesh").arg(count))
                               : (least ? tr("More than %1 elements").arg(count) : tr("About %1 elements").arg(count)));
               }
               for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
                 const QJsonObject body = value.toObject();
                 const QString why = str(body, "refused");
                 if (!why.isEmpty()) {
                   lines << tr("%1 could not be estimated: %2").arg(str(body, "name"), modelMessage(why));
                 }
               }
               note.text = lines.join(QLatin1Char('\n'));
               if (!answer.value(QStringLiteral("fits")).toBool(true)) {
                 const QJsonObject memory = answer.value(QStringLiteral("memory")).toObject();
                 note.notice = tr("Solving it needs about %1 GB of memory, more than the %2 GB the solver may use. "
                                  "A larger element size needs less.")
                                   .arg(gigabytes(memory.value(QStringLiteral("needed")).toDouble()),
                                        gigabytes(memory.value(QStringLiteral("limit")).toDouble()));
                 note.noticeLevel = NoticeLevel::Warning;
               }
               return note;
             },
             nullptr)
      .withTooltip(tr("How many elements these sizes give, estimated before any mesh is made"));
}

} // namespace mitcad
