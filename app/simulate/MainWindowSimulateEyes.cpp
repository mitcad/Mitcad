// SPDX-License-Identifier: MIT
// The studies' Show eyes and the results that follow the current study
// (mitcad#5924; app/COMMANDS.md "Simulation results: a Show eye on each
// study"). The view shows one study's results at a time, and the Browser's
// study rows say which: the eye of the study whose results are in the view
// is on, every other one off. An eye turned on shows its study's results,
// makes it the current study (its type's tab in the Simulate workspace) and
// turns the session's switch on; the shown study's eye turned off, or Hide
// Results, turns it off. While the switch is on the results follow the
// current study: a tab change, a row picked, a new, copied or edited study
// shows that study's results as it showed them last (else its type's
// default), none for a study without results. A study without results shows
// its mesh, when one was made, and one that is being solved the load steps
// kept so far (mitcad#6969). View state only: no model command, no undo step.
#include "../MainWindow.hpp"
#include "../OcctViewer.hpp"
#include "../browser/BrowserController.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "FlowStudy.hpp"
#include "NonlinearSteps.hpp"
#include "SimulationResults.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QtLogging>

namespace mitcad {

namespace {

QString kindOf(const QJsonObject& study) {
  return study.value(QStringLiteral("kind")).toString(QStringLiteral("static"));
}

// The panels whose preview owns the view's results while they are open.
bool resultsPanel(const QString& id) {
  return id == QLatin1String("simulate.results") || id == QLatin1String("simulate.show_mesh");
}

} // namespace

void MainWindow::setSimulationShown(const simulate::ResultsMesh& mesh, bool drawn) {
  m_simulationShown = mesh;
  // showSimulationField sets it after this; no other picture has one.
  m_simulationShownField = QJsonObject();
  if (drawn) {
    m_viewer->setSimulationResults(m_simulationShown);
  }
  // An airflow's vortices and moving dots (mitcad#6076).
  m_viewer->setAirflowPicture(m_simulationShown);
  followAirflowDots();
  // Any other picture than a drop study's has no motion to play
  // (mitcad#7011).
  if (!m_dropDrawing) {
    hideDropPlayer();
  }
  const QString study = m_simulationShown.empty() ? QString() : m_simulationShown.study;
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    m_controller->browser()->setSimulationResultsShown(study);
  }
  // For the UI tests: the study whose results are in the view and what
  // they show, when either changes.
  const QString line = study.isEmpty() ? QStringLiteral("Simulation results shown: none")
                                       : QStringLiteral("Simulation results shown: %1 %2")
                                             .arg(study, m_simulationShown.quantity);
  if (line != m_loggedSimulationShown) {
    const bool shownBefore = m_loggedSimulationShown != QLatin1String("Simulation results shown: none") &&
                             !m_loggedSimulationShown.isEmpty();
    const auto ofMesh = [](const QString& logged) { return logged.endsWith(QLatin1String(" element_quality")); };
    const bool meshChanged = ofMesh(m_loggedSimulationShown) != ofMesh(line);
    m_loggedSimulationShown = line;
    qInfo().noquote() << line;
    // Hide Results is enabled only while results are shown (mitcad#5947),
    // Show Mesh is Hide Mesh while the mesh is (mitcad#6725).
    if (shownBefore != !study.isEmpty() || meshChanged) {
      updateActions();
    }
  }
}

void MainWindow::clearSimulationShown() {
  animateSimulationMode(QJsonObject());
  animateSimulationSteps(QJsonObject());
  setSimulationShown(simulate::ResultsMesh());
}

void MainWindow::hideSimulationResults(const QString& by) {
  // The eye and the session's switch off (mitcad#5924): a tab change then
  // shows nothing.
  m_simulationResultsOn = false;
  m_simulationFollowed.clear();
  clearSimulationShown();
  qInfo().noquote() << QStringLiteral("Simulation results switch: off by %1").arg(by);
}

bool MainWindow::simulationStudySolved(const QString& study) {
  if (study.isEmpty()) {
    return false;
  }
  try {
    // Read from the results folder as Solve reads it when the session has
    // none: after the design is opened again, no new solve.
    const QJsonObject results = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                             {QStringLiteral("study"), study},
                                             {QStringLiteral("cache"), simulationCacheFolder()}});
    return results.value(QStringLiteral("solved")).toBool();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation results of %1 not read: %2")
                                .arg(study, logname::text(errorText(e)));
    return false;
  }
}

bool MainWindow::showSimulationStudy(const QString& study) {
  // The load steps kept so far of a study that is being solved
  // (mitcad#6969).
  const bool soFar = simulationStepsKept(study) > 0;
  if (!soFar && !simulationStudySolved(study)) {
    // A mesh made before any solve (mitcad#6149), when it was shown last.
    const QJsonObject mesh = m_simulationDisplays.value(study).value(QStringLiteral("mesh")).toObject();
    return !mesh.isEmpty() && showSimulationMesh(mesh).isEmpty();
  }
  // A running animation stops: the shown study changes.
  animateSimulationMode(QJsonObject());
  animateSimulationSteps(QJsonObject());
  // Its mesh, when a vibration study showed that last (mitcad#6852).
  if (const QJsonObject mesh = m_simulationDisplays.value(study).value(QStringLiteral("mesh")).toObject();
      !mesh.isEmpty() && kindOf(m_snapshot.simulationStudy(study)) == QLatin1String("vibration")) {
    return showSimulationMesh(mesh).isEmpty();
  }
  // Its own picture (mitcad#6074; a fatigue study's too, mitcad#6150).
  if (simulate::isFlowKind(kindOf(m_snapshot.simulationStudy(study))) || flowStudyKind(study) != nullptr) {
    return showFlowStudy(study);
  }
  QJsonObject last = m_simulationDisplays.value(study);
  if (soFar && last.value(QStringLiteral("before_solve")).toBool() && !last.contains(simulate::kMeshOverSteps)) {
    last = QJsonObject(); // the mesh from before the solve gives way to them
  }
  if (last.contains(QStringLiteral("mesh"))) {
    return showSimulationMesh(last.value(QStringLiteral("mesh")).toObject()).isEmpty();
  }
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  if (last.isEmpty() && kindOf(definition) == QLatin1String("topology")) {
    // A topology study's results are its shape.
    try {
      const QJsonObject shape = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_topology_shape")},
                                             {QStringLiteral("study"), study}});
      if (!shape.value(QStringLiteral("solved")).toBool()) {
        return false;
      }
      showTopologyShape(study, shape, 0);
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation topology shape not read: %1").arg(logname::text(errorText(e)));
      return false;
    }
    return !m_simulationShown.empty();
  }
  QJsonObject field = last;
  if (field.isEmpty()) {
    // Its type's default, as the Results panel opens: the stresses of the
    // first load case (a nonlinear study's last load step), a thermal
    // study's temperatures.
    QJsonObject results;
    try {
      results = queryObject(withStepsSoFar({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                            {QStringLiteral("study"), study}}));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1").arg(logname::text(errorText(e)));
      return false;
    }
    const QJsonArray cases = results.value(QStringLiteral("cases")).toArray();
    field.insert(QStringLiteral("study"), study);
    if (cases.isEmpty() && results.value(QStringLiteral("thermal")).isObject()) {
      field.insert(QStringLiteral("quantity"), QStringLiteral("temperature"));
    } else {
      const QString rubber = simulate::firstRubberQuantity(results); // mitcad#6862
      field.insert(QStringLiteral("quantity"), rubber.isEmpty() ? QStringLiteral("von_mises") : rubber);
      if (!cases.isEmpty()) {
        const bool steps = results.value(QStringLiteral("nonlinear")).isObject();
        field.insert(QStringLiteral("load_case"), str((steps ? cases.last() : cases.first()).toObject(), "name"));
      }
    }
    field.insert(QStringLiteral("probes"), definition.value(QStringLiteral("probes")).toArray());
  }
  if (soFar && str(field, "step_so_far") != simulate::kChosenStep) {
    field.remove(QStringLiteral("load_case")); // the last step kept
  }
  field.remove(simulate::kStepSoFar);
  m_simulationMarkers = field.value(QStringLiteral("markers")).toBool(true);
  m_simulationView = field.value(QStringLiteral("view")).toObject();
  field.remove(QStringLiteral("markers"));
  field.remove(QStringLiteral("view"));
  const QString why = showSimulationField(field);
  if (!why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation results of %1 not shown: %2").arg(study, logname::text(why));
    return false;
  }
  return true;
}

bool MainWindow::simulationMeshToShow(const QString& study) {
  // Studies without a mesh of their own; a drop study, whose pictures are
  // among theirs, has one (mitcad#7011), and so has a vibration study
  // (mitcad#6852).
  const QString kind = kindOf(m_snapshot.simulationStudy(study));
  if (simulate::isFlowKind(kind) || (flowStudyKind(study) != nullptr && kind != QLatin1String("drop") &&
                                     kind != QLatin1String("vibration"))) {
    return false;
  }
  try {
    if (!queryObject({{QStringLiteral("query"), QStringLiteral("simulation_mesh")},
                      {QStringLiteral("study"), study},
                      {QStringLiteral("brief"), true}})
             .value(QStringLiteral("meshed"))
             .toBool()) {
      return false;
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation mesh of %1 not read: %2").arg(study, logname::text(errorText(e)));
    return false;
  }
  if (!m_simulationDisplays.value(study).contains(QStringLiteral("mesh"))) {
    // Never looked at: as Show Mesh opens.
    const QJsonObject mesh{
        {QStringLiteral("study"), study}, {QStringLiteral("worst"), 10}, {QStringLiteral("quality"), true}};
    m_simulationDisplays.insert(
        study, QJsonObject{{QStringLiteral("mesh"), mesh}, {QStringLiteral("before_solve"), true}});
  }
  return true;
}

void MainWindow::simulationStudyEye(const QString& study) {
  // Every mode, also a read-only design, but not while a command's panel
  // is open (its preview owns the view).
  if (m_session) {
    showHint(tr("Close the panel first: a study's eye shows its results while no panel is open."));
    qInfo().noquote() << QStringLiteral("Simulation study eye %1: refused during a panel").arg(study);
    return;
  }
  const bool shown = !m_simulationShown.empty() && m_simulationShown.study == study;
  if (shown) {
    // Off: its results leave, and the session's switch goes off.
    m_simulationResultsOn = false;
    m_simulationFollowed.clear();
    clearSimulationShown();
    qInfo().noquote() << QStringLiteral("Simulation study eye %1: off; results switch off").arg(study);
    return;
  }
  if (simulationStepsKept(study) == 0 && !simulationStudySolved(study) && !simulationMeshToShow(study)) {
    // Nothing else changes: the other eyes, the switch and the tab stay.
    showHint(tr("%1 has no results yet: solve it first.").arg(study));
    qInfo().noquote() << QStringLiteral("Simulation study eye %1: no results").arg(study);
    return;
  }
  m_simulationResultsOn = true;
  m_simulationFollowed.clear();
  qInfo().noquote() << QStringLiteral("Simulation study eye %1: on; results switch on").arg(study);
  // The current study, its type's tab shown in the Simulate workspace
  // (outside it the workspace stays); the results follow it.
  setSimulationStudy(study);
  followSimulationResults();
  followSimulationGlyphs();
}

void MainWindow::followSimulationResults() {
  // A deleted or renamed study's results leave the view (also by undo and
  // redo): its eye goes off.
  if (!m_simulationShown.empty() && m_snapshot.simulationStudy(m_simulationShown.study).isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation results of %1 taken off: the study is gone")
                             .arg(m_simulationShown.study);
    m_simulationFollowed.clear();
    clearSimulationShown();
  }
  if (!m_simulationResultsOn) {
    return;
  }
  // The Results and Show Mesh panels' previews own the view while open.
  if (m_session && (resultsPanel(m_session->def().id) || flowResultsPanel(m_session->def().id))) {
    return;
  }
  const QString study = simulationStudy();
  if (!m_simulationShown.empty() && m_simulationShown.study == study) {
    return;
  }
  if (m_simulationShown.empty() && m_simulationFollowed == study) {
    return; // asked already: it has none
  }
  m_simulationFollowed = study;
  clearSimulationShown();
  const bool shown = showSimulationStudy(study);
  qInfo().noquote() << QStringLiteral("Simulation results follow %1: %2")
                           .arg(study.isEmpty() ? QStringLiteral("no study") : study,
                                shown ? QStringLiteral("shown") : QStringLiteral("none"));
}

void MainWindow::followSimulationResultsTab() {
  endTestFlight(QStringLiteral("another tab")); // mitcad#6077
  // A study type's tab: an open Results or Show Mesh panel ends as Cancel
  // first (its results are the other study's). Leaving the Simulate
  // workspace keeps the results shown.
  if (!simulationTabKind().isEmpty() && m_session &&
      (resultsPanel(m_session->def().id) || flowPanel(m_session->def().id))) {
    const QPointer<CommandSession> panel = m_session;
    qInfo().noquote() << QStringLiteral("Simulation panel %1 cancelled by the tab change").arg(panel->def().id);
    panel->cancel();
  }
  followSimulationResults();
}

} // namespace mitcad
