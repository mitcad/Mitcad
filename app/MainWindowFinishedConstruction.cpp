// SPDX-License-Identifier: MIT
// Preferences › Sketch › Hide construction geometry of finished sketches
// (mitcad#5841, GitHub mitcad/Mitcad#1835; the setting and its rule in
// sketch/FinishedConstruction.hpp): the shown sketches that are not edited
// leave their construction curves out of the view, drawn and picked again
// while a command's input takes sketch curves. A view state of the window:
// no model command, nothing saved in the design, no undo step.

#include "MainWindow.hpp"

#include <utility>

#include <QDebug>
#include <QMap>
#include <QStringList>

#include "OcctViewer.hpp"
#include "sketch/SketchPreferences.hpp"

namespace mitcad {

void MainWindow::installFinishedConstruction() {
  // Turned on or off in Preferences, by Restore Defaults or an import: the
  // sketches drawn again at once from the entities the last refresh made.
  connect(&sketch::SketchPreferenceNotifier::instance(),
          &sketch::SketchPreferenceNotifier::finishedConstructionChanged, this, [this](bool) {
            if (m_viewer != nullptr) {
              setShownSketchEntities(allShownSketchEntities());
            }
          });
}

void MainWindow::followConstructionPicks(SelectFilter filter) {
  // An input that takes sketch curves (Revolve's Axis, Project's picks,
  // ...): every shown sketch's construction curves drawn and pickable for
  // its time, hidden again once no input takes them (the command ended).
  const bool takes = bool(filter & SelectKind::SketchCurve);
  if (takes == m_inputTakesSketchCurves) {
    return;
  }
  m_inputTakesSketchCurves = takes;
  redrawBrowserSketchHover(); // a sketch's Browser row under the pointer (mitcad#6768)
  if (m_viewer != nullptr && sketch::hideFinishedConstruction()) {
    setShownSketchEntities(allShownSketchEntities());
  }
}

std::vector<SketchEntityDisplay> MainWindow::allShownSketchEntities() const {
  return m_sketchDisplayFull.empty() ? m_sketchDisplay : m_sketchDisplayFull;
}

void MainWindow::setShownSketchEntities(std::vector<SketchEntityDisplay> entities) {
  QMap<QString, int> leftOut; // by sketch
  if (!sketch::hideFinishedConstruction()) {
    m_viewer->setSketchEntities(entities);
    // The lists before are freed later (mitcad#6402).
    m_viewer->releaseLater(std::exchange(m_sketchDisplayFull, {}),
                           std::exchange(m_sketchDisplay, std::move(entities)));
  } else {
    // The edited sketch, 2D or 3D, keeps all of its construction geometry.
    const QString edited = editingSketchUid();
    std::vector<SketchEntityDisplay> shown;
    shown.reserve(entities.size());
    for (const SketchEntityDisplay& entity : entities) {
      const bool sketchLeavesOut = sketch::leavesOutConstructionOf(
          true, !edited.isEmpty() && entity.sketch == edited, m_inputTakesSketchCurves);
      if (sketchLeavesOut &&
          sketch::isLeftOutConstruction(entity.construction, entity.geometry, entity.centerline, entity.reference)) {
        ++leftOut[entity.sketch];
      } else {
        shown.push_back(entity);
      }
    }
    m_viewer->setSketchEntities(shown);
    m_viewer->releaseLater(std::exchange(m_sketchDisplayFull, std::move(entities)),
                           std::exchange(m_sketchDisplay, std::move(shown)));
  }
  // For UI tests: whose construction curves the view leaves out, when that
  // changes ("Construction curves hidden: F1 (1), F4 (2)").
  QStringList parts;
  for (auto it = leftOut.cbegin(); it != leftOut.cend(); ++it) {
    parts << QStringLiteral("%1 (%2)").arg(it.key()).arg(it.value());
  }
  const QString logged = parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
  if (logged != m_loggedConstructionLeftOut) {
    m_loggedConstructionLeftOut = logged;
    qDebug().noquote() << QStringLiteral("Construction curves hidden: %1").arg(logged);
  }
}

} // namespace mitcad
