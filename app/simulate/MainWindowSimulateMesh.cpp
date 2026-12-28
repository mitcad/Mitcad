// SPDX-License-Identifier: MIT
// A study's mesh before its solve in the Simulate workspace (mitcad#6149;
// app/COMMANDS.md "The Simulate workspace: load cases, forces by geometry,
// reactions and the mesh before the solve"): Generate Mesh makes the current
// study's mesh on a worker thread, with its progress in the status line (the
// body under way, what is done to it, and how large a large mesh will be,
// mitcad#6747) and Cancel Solve, and opens Show Mesh on it; Solve uses it
// while nothing it depends on has changed. Mesh Settings' estimate counts the
// elements the typed sizes give, and says when the solve would not fit in
// memory: counted on a worker thread too, the panel never waits for it, and
// only the sizes typed last are answered.
#include "../MainWindow.hpp"

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "MeshCountText.hpp"
#include "MeshingText.hpp"
#include "SimulationUnits.hpp"

#include <exception>
#include <functional>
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

// "2.7 GB", kept on one line.
QString gigabytes(double bytes) {
  const double size = bytes / (1024.0 * 1024.0 * 1024.0);
  return simulate::keptTogether(MainWindow::tr("%1 GB").arg(QLocale().toString(size, 'f', size < 10.0 ? 1 : 0)));
}

} // namespace

// A meshing that runs: its study, the job prepared on the document's thread,
// about how many elements it will make, and what the worker brought back.
struct MainWindow::SimulationMeshRun {
  QString study;
  double elements = 0.0;
  std::optional<rust::Box<SimulationMeshing>> prepared;
  QByteArray answer;
  QString error;
  std::function<void()> cancelCount; // of the estimate counted beside it

  // How far it is, by the model; empty when the study's mesh is taken as it
  // is.
  QJsonObject progress() const {
    const rust::String text = (*prepared)->progress();
    return QJsonDocument::fromJson(QByteArray(text.data(), static_cast<qsizetype>(text.size()))).object();
  }
};

// Mesh Settings' estimate: the request asked last, the one being counted,
// and the last answer with the request it is of.
struct MainWindow::SimulationMeshEstimateRun {
  QByteArray asked;
  bool running = false;
  QByteArray answered;
  QJsonObject answer; // empty with `refused`: why there is none
  QString refused;
  std::function<void()> cancel; // of the count that runs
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
    qInfo().noquote() << QStringLiteral("Simulation mesh of %1 refused: %2").arg(study, logname::text(modelText(e)));
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  m_simulationMeshing = run;
  m_simulationMeshStudy = study;
  m_simulationMeshOf = {study, simulationIdentity(study)};
  m_simulationMeshCanceling = false;
  updateActions(); // Solve is its Cancel Solve (mitcad#6426)
  qInfo().noquote() << QStringLiteral("Simulation mesh of %1 started").arg(study);
  // About how many elements the bodies' volume takes is known at once; the
  // estimate, which reads their surfaces too, takes its place when it comes.
  const QJsonObject first = run->progress();
  run->elements = first.value(QStringLiteral("about_elements")).toDouble();
  // Cancel beside the progress (mitcad#6426).
  showSimulationProgress(simulate::meshingText(study, run->elements, first), SimulationWork::Solve);
  auto* timer = new QTimer(this);
  timer->setInterval(250);
  connect(timer, &QTimer::timeout, this, [this, run] {
    if (m_simulationMeshing != run) {
      return; // let go with its design (detachSimulationWork)
    }
    showSimulationProgress(simulate::meshingText(simulationWorkName(m_simulationMeshStudy, m_simulationMeshOf),
                                                 run->elements, run->progress()),
                           SimulationWork::Solve);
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
  keepSimulationThread(thread); // waited for when the window closes (mitcad#6426)
  connect(thread, &QThread::finished, this, [this, run, thread, timer] {
    timer->stop();
    timer->deleteLater();
    thread->deleteLater();
    if (m_simulationMeshing != run) { // its design closed before it stopped
      qInfo().noquote() << QStringLiteral("Simulation mesh of %1 ended after its design closed").arg(run->study);
      return;
    }
    const bool gone = m_simulationMeshStudy.isEmpty(); // its study was deleted (mitcad#7414)
    run->study = gone ? m_simulationMeshOf.name : m_simulationMeshStudy;
    m_simulationMeshing.reset();
    m_simulationMeshStudy.clear();
    m_simulationMeshCanceling = false;
    m_simulationMeshedKnown.clear(); // Show Mesh has something to show now
    updateActions();
    if (!run->error.isEmpty()) {
      const bool cancelled = run->error.endsWith(QStringLiteral("the analysis was canceled"));
      qInfo().noquote() << QStringLiteral("Simulation mesh of %1 stopped: %2")
                               .arg(run->study, logname::text(run->error));
      // A meshing stopped keeps no mesh; one made before stays (mitcad#6426).
      showStatus(cancelled ? tr("Meshing %1 was canceled: no new mesh is kept.").arg(run->study)
                           : userText(run->error),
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
    if (gone) {
      showStatus(tr("%1 was deleted meanwhile: Undo brings it back with its mesh.").arg(run->study),
                 NoticeLevel::Information);
      return;
    }
    showStatus(simulate::meshedText(run->study, elements), NoticeLevel::Success);
    // Shown at once, unless the user went on to something else meanwhile.
    if (m_mode == Mode::Idle && !m_session && run->study == simulationStudy()) {
      if (showMeshHides()) {
        clearSimulationShown(); // the mesh before this one; the command is Show Mesh again
      }
      if (const CommandDef* def = m_registry->find(QStringLiteral("simulate.show_mesh"))) {
        startFeatureCommand(*def, QString(), QJsonObject());
      }
    }
  });
  timer->start();
  thread->start();
  if (first.isEmpty()) {
    return;
  }
  // The meshing runs meanwhile, and does not wait for the answer.
  run->cancelCount = countSimulationElements(
      compactJson(QJsonObject{{QStringLiteral("study"), study}}),
      [run](const QJsonObject& answer, const QString& refused) {
        run->cancelCount = nullptr;
        if (!refused.isEmpty()) {
          qInfo().noquote() << QStringLiteral("Simulation mesh of %1 not estimated: %2")
                                   .arg(run->study, logname::text(refused));
          return;
        }
        qInfo().noquote() << QStringLiteral("Simulation mesh of %1: %2 elements estimated")
                                 .arg(run->study)
                                 .arg(answer.value(QStringLiteral("elements")).toInteger());
        // A body that could not be counted is missing from it: the volume's
        // number stays then.
        const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
        for (const QJsonValue& body : bodies) {
          if (!str(body.toObject(), "refused").isEmpty()) {
            return;
          }
        }
        run->elements = answer.value(QStringLiteral("elements")).toDouble();
      });
}

bool MainWindow::cancelSimulationMeshing() {
  if (!m_simulationMeshing || m_simulationMeshCanceling) {
    return false;
  }
  m_simulationMeshCanceling = true; // Cancel Solve disabled until it stops (mitcad#6426)
  qInfo().noquote() << QStringLiteral("Simulation mesh of %1 cancelling").arg(m_simulationMeshing->study);
  (*m_simulationMeshing->prepared)->cancel();
  if (m_simulationMeshing->cancelCount) {
    m_simulationMeshing->cancelCount();
  }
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
      qWarning().noquote() << QStringLiteral("Simulation mesh of %1 not read: %2")
                                  .arg(study, logname::text(errorText(e)));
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
  // A count that runs is stopped, and its answer is nobody's.
  if (m_simulationMeshEstimate && m_simulationMeshEstimate->cancel) {
    m_simulationMeshEstimate->cancel();
  }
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
    run->cancel = nullptr;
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
                              : QStringLiteral("Simulation mesh estimate refused: %1").arg(logname::text(refused)));
    if (m_session && m_session->def().id == kMeshSettings) {
      m_session->refreshInputs();
    }
  };
  run->running = true;
  run->cancel = countSimulationElements(asked, done);
}

std::function<void()> MainWindow::countSimulationElements(
    const QByteArray& request, const std::function<void(const QJsonObject& answer, const QString& refused)>& done) {
  struct Count {
    std::optional<rust::Box<SimulationMeshEstimate>> prepared;
    QByteArray answer;
    QString error;
  };
  auto count = std::make_shared<Count>();
  try {
    count->prepared.emplace(idleDocument().prepare_simulation_mesh_estimate(rustStr(request)));
  } catch (const std::exception& e) {
    done(QJsonObject(), errorText(e));
    return {};
  }
  QThread* thread = QThread::create([count] {
    try {
      const rust::String answer = (*count->prepared)->run();
      count->answer = QByteArray(answer.data(), static_cast<qsizetype>(answer.size()));
    } catch (const std::exception& e) {
      count->error = modelText(e);
    }
  });
  thread->setObjectName(QStringLiteral("simulation mesh estimate"));
  keepSimulationThread(thread);
  connect(thread, &QThread::finished, this, [thread, count, done] {
    thread->deleteLater();
    done(QJsonDocument::fromJson(count->answer).object(), count->error.isEmpty() ? QString() : userText(count->error));
  });
  thread->start();
  return [count] { (*count->prepared)->cancel(); };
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
                 lines << simulate::meshEstimateText(elements, answer.value(QStringLiteral("at_least")).toBool(),
                                                     state.checked(QStringLiteral("converge")));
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
                 //: %1 and %2 amounts of memory with their unit ("2.7 GB").
                 note.notice = tr("Solving it needs about %1 of memory, more than the %2 the solver may use. "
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
