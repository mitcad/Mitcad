// SPDX-License-Identifier: MIT
// The Simulate workspace's glyphs and probes (mitcad#1335 section 14,
// mitcad#3881; app/COMMANDS.md "The Simulate workspace: glyphs, probes and
// sections"): while the Simulate workspace is shown (mitcad#5712, on any
// of its study types' tabs and while sketching in it), the current study's
// supports, loads and contacts are drawn on its bodies (the
// simulation_glyphs query, view/SimulationGlyphsOverlay.cpp), read again
// after every change of the design, of the tab and of the current study;
// Results' probes are picked on the bodies, each click's point taken into
// the design's coordinates through the occurrence it was picked in.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"
#include "SimulationGlyphs.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace mitcad {

void MainWindow::followSimulationGlyphs() {
  // After every change of the design and of the tab: the studies' solved
  // states are read again (the buttons' checks, mitcad#5947).
  m_simulationSolvedKnown.clear();
  m_simulationMeshedKnown.clear(); // and whether they have a mesh (mitcad#6149)
  simulate::GlyphSet glyphs;
  const QString study = simulateWorkspaceShown() ? simulationStudy() : QString();
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  if (str(definition, "kind") == QLatin1String("airflow")) {
    // An airflow study's wind and ground (mitcad#6076).
    glyphs = airflowGlyphs(study, definition.value(QStringLiteral("airflow")).toObject());
  } else if (!study.isEmpty()) {
    try {
      glyphs = simulate::GlyphSet::of(
          queryObject({{QStringLiteral("query"), QStringLiteral("simulation_glyphs")}, {QStringLiteral("study"), study}}));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation glyphs not read: %1").arg(errorText(e));
    }
  }
  m_viewer->setSimulationGlyphs(glyphs);
}

QJsonArray MainWindow::simulationProbeAt(const SelectionItem& item) const {
  if (!item.at) {
    return QJsonArray();
  }
  gp_Pnt point((*item.at)[0], (*item.at)[1], (*item.at)[2]);
  // A body of a component: from the component's coordinates into the
  // design's, as the study places it.
  const auto placement = m_placements.constFind(item.occurrence);
  if (!item.occurrence.isEmpty() && placement != m_placements.constEnd()) {
    point.Transform(placement.value());
  }
  return QJsonArray{point.X(), point.Y(), point.Z()};
}

} // namespace mitcad
