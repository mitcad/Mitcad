// SPDX-License-Identifier: MIT
// Which study a name is (mitcad#7414; app/command-notes/
// simulation-study-identity.md). A deleted study's name is free again, so
// what the window keeps by a study's name (what it showed last, its report
// views, a drop's moment, the work that runs for it) is followed by the
// study's identity in the simulation_studies answer: put aside when the name
// is no longer that study's, and back when Undo or Redo brings the study
// back.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <algorithm>
#include <iterator>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

namespace mitcad {

qint64 MainWindow::simulationIdentity(const QString& study) const {
  return m_snapshot.simulationStudy(study).value(QStringLiteral("identity")).toInteger();
}

QString MainWindow::simulationWorkName(const QString& study, const SimulationWorkOf& work) const {
  //: A simulation study that was deleted while it is solved; %1 its name.
  return study.isEmpty() ? tr("%1 (deleted)").arg(work.name) : study;
}

QString MainWindow::simulationGoneText(const QString& study) const {
  return tr("%1 was deleted meanwhile: Undo brings it back with its results.").arg(study);
}

void MainWindow::followSimulationStudies() {
  QHash<QString, qint64> now;
  QHash<qint64, QString> names;
  for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
    const QJsonObject study = value.toObject();
    const qint64 identity = study.value(QStringLiteral("identity")).toInteger();
    now.insert(str(study, "name"), identity);
    names.insert(identity, str(study, "name"));
  }
  if (now == m_simulationIdentities) {
    return;
  }
  const QHash<QString, qint64> before = std::exchange(m_simulationIdentities, now);
  for (auto it = before.cbegin(); it != before.cend(); ++it) {
    if (now.value(it.key()) != it.value()) {
      setSimulationStudyAside(it.key(), it.value());
    }
  }
  for (auto it = now.cbegin(); it != now.cend(); ++it) {
    if (before.value(it.key()) != it.value()) {
      takeSimulationStudyBack(it.key(), it.value());
    }
  }
  // The name of each running work's study; empty while that is deleted, so
  // that no other study passes for it.
  bool changed = false;
  const auto follow = [&names, &changed](bool runs, QString& study, SimulationWorkOf& work) {
    const QString name = runs ? names.value(work.identity) : study;
    if (name == study) {
      return;
    }
    study = name;
    changed = true;
    if (!name.isEmpty()) {
      work.name = name;
    }
    qInfo().noquote() << QStringLiteral("Simulation work of %1: its study is %2")
                             .arg(work.name, name.isEmpty() ? QStringLiteral("deleted") : QStringLiteral("there"));
  };
  follow(m_simulationSolve != nullptr, m_simulationSolveStudy, m_simulationSolveOf);
  follow(m_simulationMeshing != nullptr, m_simulationMeshStudy, m_simulationMeshOf);
  follow(m_flowRange != nullptr, m_flowRangeStudy, m_flowRangeOf);
  if (changed) {
    updateActions(); // Solve is another study's, or its Cancel Solve again
  }
}

void MainWindow::setSimulationStudyAside(const QString& study, qint64 identity) {
  AsideStudy aside;
  aside.name = study;
  aside.display = m_simulationDisplays.take(study);
  m_simulationSymbolsHidden.remove(study);
  m_simulationSymbolsOnMesh.remove(study);
  if (const auto moment = m_dropMoments.constFind(study); moment != m_dropMoments.cend()) {
    aside.moment = moment.value();
    m_dropMoments.erase(moment);
  }
  const auto own = std::stable_partition(m_simulationReportViews.begin(), m_simulationReportViews.end(),
                                         [&study](const SimulationReportView& view) { return view.study != study; });
  aside.views.assign(std::make_move_iterator(own), std::make_move_iterator(m_simulationReportViews.end()));
  m_simulationReportViews.erase(own, m_simulationReportViews.end());
  if (!aside.display.isEmpty() || aside.moment || !aside.views.empty()) {
    m_simulationAside.insert(identity, aside);
  }
  if (str(m_convergenceLive, "study") == study) {
    m_convergenceLive = QJsonObject();
  }
  if (m_flowSolveAgain == study) {
    m_flowSolveAgain.clear();
  }
  if (m_simulationFollowed == study) {
    m_simulationFollowed.clear();
  }
  // Another study has the name already (one that is gone:
  // followSimulationResults).
  if (!m_simulationShown.empty() && m_simulationShown.study == study && m_simulationIdentities.contains(study)) {
    qInfo().noquote() << QStringLiteral("Simulation results of %1 taken off: the study is another one").arg(study);
    clearSimulationShown();
  }
}

void MainWindow::takeSimulationStudyBack(const QString& study, qint64 identity) {
  const auto found = m_simulationAside.constFind(identity);
  // What a renamed study showed names it as it was called.
  if (found == m_simulationAside.cend() || found->name != study) {
    return;
  }
  const AsideStudy aside = found.value();
  m_simulationAside.erase(found);
  if (!aside.display.isEmpty()) {
    m_simulationDisplays.insert(study, aside.display);
  }
  if (aside.moment) {
    m_dropMoments.insert(study, *aside.moment);
  }
  m_simulationReportViews.insert(m_simulationReportViews.end(), aside.views.begin(), aside.views.end());
}

} // namespace mitcad
