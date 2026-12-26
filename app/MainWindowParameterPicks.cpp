// SPDX-License-Identifier: MIT
// Parameter names picked from the view into a feature panel's value field
// (mitcad#250; framework/ParameterPicker.hpp): what the window tells a
// running command about the sketches the view shows, and the click on a
// dimension of the edited sketch that puts its name into a sketch command
// panel's field (mitcad#5999).
#include "MainWindow.hpp"

#include <utility>

#include <QtLogging>

#include <TopLoc_Location.hxx>

namespace mitcad {

std::vector<CommandHost::ShownSketch> MainWindow::shownSketches() const {
  // As showSketches() shows them (also those a command shows for its time,
  // mitcad#546), without one sketch mode edits (it draws its own
  // dimensions).
  std::vector<ShownSketch> shown;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (!feature.isSketch() || !feature.succeeded() || !sketchShown(feature.uid) ||
        (m_sketch->isActive() && feature.uid == m_sketch->uid())) {
      continue;
    }
    ShownSketch entry{feature.uid, gp_Trsf()};
    const QString occurrence = placingOccurrence(feature.uid);
    if (!occurrence.isEmpty()) {
      if (!sketchDrawnAt(occurrence)) {
        continue; // the component's occurrence is hidden, or isolated out (mitcad#4455)
      }
      entry.placement = placementOf(occurrence).Transformation();
    }
    shown.push_back(std::move(entry));
  }
  return shown;
}

// The edited sketch's own dimensions, which sketch mode draws (mitcad#5999):
// a click on one puts its name into the value field of a command's panel in
// the sketch, under the labels' rule, unless the active input picks the
// dimensions itself (Size Dimension, mitcad#3525).
bool MainWindow::sketchDimensionsInsertable() const {
  return m_session && m_commandInSketch && !sketchDimensionsPickable() &&
         !m_session->parameterPickField().isEmpty();
}

bool MainWindow::insertSketchDimension(const QString& dimension, const QString& parameter) {
  if (!sketchDimensionsInsertable()) {
    return false;
  }
  const QString command = m_session->def().name;
  const QString field = m_session->parameterPickField();
  if (!m_session->insertPickedParameter(parameter)) {
    return false;
  }
  // For UI tests: "Sketch dimension k3 inserted into Rectangular Pattern
  // distance1: d8".
  qDebug().noquote() << QStringLiteral("Sketch dimension %1 inserted into %2 %3: %4")
                            .arg(dimension, command, field, parameter);
  return true;
}

void MainWindow::refusePreviewedDimension(const QString& dimension) {
  if (m_session) {
    m_session->refuseSketchPreviewItem({SelectKind::SketchDimension, editingSketchUid(), dimension, QString()});
  }
}

} // namespace mitcad
