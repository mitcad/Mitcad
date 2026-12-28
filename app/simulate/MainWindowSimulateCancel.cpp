// SPDX-License-Identifier: MIT
// Stopping a simulation where the user sees it (mitcad#6426;
// app/command-notes/simulate-stop.md): the solve, the meshing or the
// parameter range that runs is stopped by Solve's button (Cancel Solve or
// Cancel Range while its study's work runs), by Cancel beside its progress
// in any workspace, or by its study's Browser menu. The cancel says
// "Canceling …" at once, Cancel Solve stays disabled until the worker has
// stopped, and the end says in words what is kept. Closing the design or
// MitCad stops the work and waits for it only as long as its stages take to
// stop.
#include "../MainWindow.hpp"

#include <QCoreApplication>
#include <QDeadlineTimer>
#include <QEvent>
#include <QThread>
#include <QVariant>
#include <QtLogging>

#include <utility>

namespace mitcad {
namespace {

// How long closing waits for the workers (ms): every stage of our own stops
// within 2 s of a cancel; a stage that does not (a sparse direct
// factorization, which runs to its end) is left to end alone.
constexpr int kStopWait = 3000;

// A worker's property once its design closed before it stopped: the next
// design's closing does not wait for it again.
constexpr const char* kLetGo = "simulationLetGo";

} // namespace

QString MainWindow::simulationWorkStudy() const {
  if (!m_simulationSolveStudy.isEmpty()) {
    return m_simulationSolveStudy;
  }
  if (!m_simulationMeshStudy.isEmpty()) {
    return m_simulationMeshStudy;
  }
  return m_flowRangeStudy;
}

QString MainWindow::simulationWorkText() const {
  if (m_simulationSolve != nullptr) {
    return tr("%1 is being solved").arg(simulationWorkName(m_simulationSolveStudy, m_simulationSolveOf));
  }
  if (m_simulationMeshing != nullptr) {
    return tr("%1 is being meshed").arg(simulationWorkName(m_simulationMeshStudy, m_simulationMeshOf));
  }
  if (m_flowRange != nullptr) {
    return tr("%1's parameter range is being solved").arg(simulationWorkName(m_flowRangeStudy, m_flowRangeOf));
  }
  return QString();
}

QString MainWindow::simulationCancelName(const QString& study) const {
  if (study.isEmpty()) {
    return QString();
  }
  if (study == m_flowRangeStudy) {
    return tr("Cancel Range");
  }
  if (study == m_simulationSolveStudy || study == m_simulationMeshStudy) {
    return tr("Cancel Solve");
  }
  return QString();
}

void MainWindow::cancelSimulationWork(SimulationWork work) {
  bool canceled = false;
  if (work != SimulationWork::Range) {
    canceled = cancelSimulationSolve() || canceled;
    canceled = cancelSimulationMeshing() || canceled;
  }
  if (work != SimulationWork::Solve) {
    cancelFlowRange(); // says so itself, as its panel's Cancel Range does
  }
  if (!canceled) {
    return;
  }
  // At once, before the worker has stopped: what the click did.
  const QString text = simulationCancelingText(work);
  qInfo().noquote() << QStringLiteral("Simulation work canceling: %1").arg(text);
  showStatus(text, NoticeLevel::Progress);
  updateActions(); // Cancel Solve disabled until the worker has stopped
}

QString MainWindow::simulationCancelingText(SimulationWork work) const {
  if (work != SimulationWork::Range && m_simulationSolveCanceling) {
    const QString study = simulationWorkName(m_simulationSolveStudy, m_simulationSolveOf);
    // A sparse direct factorization runs to its end (mitcad#6426).
    if (m_simulationSolveStage == QLatin1String("factorisation")) {
      return tr("Canceling %1: it stops once the present stage, the factorization, has ended…")
          .arg(study);
    }
    return tr("Canceling %1…").arg(study);
  }
  if (work != SimulationWork::Range && m_simulationMeshCanceling) {
    return tr("Canceling the meshing of %1…").arg(simulationWorkName(m_simulationMeshStudy, m_simulationMeshOf));
  }
  if (work != SimulationWork::Solve && m_flowRangeCanceling) {
    return tr("Canceling %1's parameter range…").arg(simulationWorkName(m_flowRangeStudy, m_flowRangeOf));
  }
  return QString();
}

void MainWindow::showSimulationProgress(const QString& text, SimulationWork work) {
  const bool canceling = work == SimulationWork::Range ? m_flowRangeCanceling
                                                       : m_simulationSolveCanceling || m_simulationMeshCanceling;
  if (canceling) {
    showStatus(simulationCancelingText(work), NoticeLevel::Progress);
    return;
  }
  // Cancel beside the progress (mitcad#1335 section 14), in any workspace.
  showActionStatus(text, NoticeLevel::Progress, tr("Cancel"), [this, work] { cancelSimulationWork(work); },
                   QString(),
                   work == SimulationWork::Range ? tr("Stops the parameter range and keeps its finished steps")
                                                 : tr("Stops the solve or the meshing that is running"));
}

QString MainWindow::simulationCanceledText(const QString& study) {
  // Solved before: its results of then stay (a cancel writes nothing).
  if (simulationStudySolved(study)) {
    return tr("Solving %1 was canceled: nothing of this solve is kept, and its earlier results stay.").arg(study);
  }
  return tr("Solving %1 was canceled: nothing of it is kept.").arg(study);
}

void MainWindow::keepSimulationThread(QThread* thread) {
  m_simulationThreads.removeAll(QPointer<QThread>());
  m_simulationThreads.append(thread);
}

bool MainWindow::stopSimulationWork(const char* why, bool settle) {
  m_simulationThreads.removeAll(QPointer<QThread>());
  if (m_simulationThreads.isEmpty()) {
    return true;
  }
  qInfo().noquote() << QStringLiteral("Simulation work stopped: %1").arg(QString::fromLatin1(why));
  cancelSimulationSolve();
  cancelSimulationMeshing();
  dropSimulationMeshEstimate(); // of the design that goes
  stopFlowRange(); // nothing said: the window or its design goes
  const QDeadlineTimer deadline(kStopWait);
  bool stopped = true;
  for (const QPointer<QThread>& thread : std::as_const(m_simulationThreads)) {
    if (thread == nullptr || (settle && thread->property(kLetGo).toBool())) {
      continue;
    }
    if (!thread->wait(deadline)) {
      // It ends alone, and goes then.
      stopped = false;
      thread->setProperty(kLetGo, true);
      qInfo().noquote() << QStringLiteral("Simulation work %1 still running after %2 ms: it ends alone")
                               .arg(thread->objectName())
                               .arg(kStopWait);
      connect(thread.data(), &QThread::finished, thread.data(), &QObject::deleteLater);
    }
  }
  // The workers' ends (their finished handlers, queued to this window) run
  // now, while the design they are about still is the window's; not while
  // the window goes.
  if (settle) {
    QCoreApplication::sendPostedEvents(this, QEvent::MetaCall);
  }
  if (!stopped) {
    detachSimulationWork();
    if (settle) {
      updateActions(); // Solve is the next design's
    }
  }
  return stopped;
}

void MainWindow::detachSimulationWork() {
  // Each worker's progress timer and finished handler look at whether its
  // run is still the window's: let go here, they only clean up after it.
  for (const QString& study : {m_simulationSolveStudy, m_simulationMeshStudy, m_flowRangeStudy}) {
    if (!study.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Simulation work of %1 let go: it ends alone").arg(study);
    }
  }
  m_simulationSolve.reset();
  m_simulationSolveStudy.clear();
  m_simulationSolveCanceling = false;
  m_simulationSolveStage.clear();
  m_convergenceLive = QJsonObject(); // that design's (mitcad#7002)
  m_flowSolveAgain.clear();
  m_airflowSolve = AirflowSolve();
  m_simulationMeshing.reset();
  m_simulationMeshStudy.clear();
  m_simulationMeshCanceling = false;
  m_flowRange.reset();
  m_flowRangeStudy.clear();
  m_flowRangeCanceling = false;
}

} // namespace mitcad
