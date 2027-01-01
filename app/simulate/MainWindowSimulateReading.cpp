// SPDX-License-Identifier: MIT
// The reading under the pointer over a structural study's results
// (mitcad#8205, app/command-notes/simulate-results-reading.md): what the view
// asks the model for when the pointer comes to another element.
#include "../MainWindow.hpp"
#include "../OcctViewer.hpp"
#include "../mcp/LogNames.hpp"
#include "ResultsReading.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <exception>
#include <memory>

#include <QtLogging>

namespace mitcad {

void MainWindow::setUpSimulationReading() {
  m_viewer->setSimulationReader([this](const simulate::ResultsMesh& mesh, int triangle) {
    return simulationElementReading(mesh, triangle);
  });
}

std::shared_ptr<const simulate::ElementReading>
MainWindow::simulationElementReading(const simulate::ResultsMesh& mesh, int triangle) const {
  // A job has the design: the pointer does not wait for it, the next move asks
  // again.
  if (!modelReadsWithoutWaiting()) {
    return nullptr;
  }
  try {
    auto reading = std::make_shared<simulate::ElementReading>(
        simulate::ElementReading::of(queryObject(withStepsSoFar(simulate::elementQuery(mesh, triangle))),
                                     simulate::unitsFor(lengthUnit()), simulate::elementOffset(mesh, triangle)));
    if (reading->nodes.empty()) {
      return nullptr;
    }
    return reading;
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation reading refused: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return nullptr;
  }
}

} // namespace mitcad
