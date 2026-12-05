// SPDX-License-Identifier: MIT
// The constraints and dimensions of the curve or point the pointer rests
// on, shown and highlighted (mitcad#3205, GitHub mitcad/Mitcad#782), and
// the Sketch shortcut that shows or hides the constraints and dimensions
// together: SketchController's part (HoverReveal.hpp has the model's).
#include "SketchController.hpp"

#include <QDebug>
#include <QtLogging>

#include "HoverReveal.hpp"
#include "SketchOverlay.hpp"

namespace mitcad::sketch {

void SketchController::followReveal() {
  if (!isActive()) {
    return;
  }
  // A curve or point of the sketch under the pointer with no tool, press
  // or drag and no command's panel: resting on it reveals its annotations.
  // Another one is a new rest, one already shown none.
  const bool geometry = !m_hover.isEmpty() && !m_tool && !m_pressed && !m_dragging && !m_paused &&
                        (m_model.curve(m_hover) != nullptr || m_model.point(m_hover) != nullptr);
  if (geometry && m_hover != m_revealed) {
    if (m_hover != m_revealCandidate || !m_revealTimer.isActive()) {
      m_revealCandidate = m_hover;
      m_revealTimer.start();
    }
  } else {
    m_revealCandidate.clear();
    m_revealTimer.stop();
  }
  if (m_revealed.isEmpty()) {
    return;
  }
  if (revealHeld()) {
    m_revealLinger.stop();
  } else if (!m_revealLinger.isActive()) {
    m_revealLinger.start();
  }
}

bool SketchController::revealHeld() const {
  if (m_revealed.isEmpty() || m_pointerOut) {
    return false;
  }
  return m_hover == m_revealed || annotationRevealed(m_pointerAnnotation);
}

void SketchController::revealAtRest() {
  if (!isActive() || m_revealCandidate.isEmpty() || m_revealCandidate != m_hover || m_tool || m_pressed ||
      m_dragging || m_paused) {
    return;
  }
  const QString entity = m_revealCandidate;
  m_revealCandidate.clear();
  m_revealLinger.stop();
  m_revealed = entity;
  m_revealedIds = relatedAnnotations(m_model, entity);
  // For UI tests: what the rest shows, and which of it Show dimensions or
  // Show constraints hides.
  const QStringList constraints = relatedConstraintIds(m_model, entity, m_revealedIds);
  const QStringList dimensions = relatedDimensionIds(m_model, m_revealedIds);
  const auto listed = [](const QStringList& ids) {
    return ids.isEmpty() ? QStringLiteral("none") : ids.join(QLatin1Char(' '));
  };
  QStringList hidden;
  if (!m_showConstraints && !constraints.isEmpty()) {
    hidden << QStringLiteral("constraints");
  }
  if (!m_showDimensions && !dimensions.isEmpty()) {
    hidden << QStringLiteral("dimensions");
  }
  qDebug().noquote() << QStringLiteral("Sketch hover reveals %1: constraints %2; dimensions %3; hidden kinds shown: %4")
                            .arg(entity, listed(constraints), listed(dimensions), listed(hidden));
  // The pointer left the view while it rested (the view keeps its last
  // hover): it goes again after the linger.
  if (!revealHeld()) {
    m_revealLinger.start();
  }
  m_overlay->update();
}

void SketchController::clearReveal(const QString& why) {
  m_revealTimer.stop();
  m_revealCandidate.clear();
  m_revealLinger.stop();
  if (m_revealed.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Sketch hover reveal of %1 ended (%2)").arg(m_revealed, why);
  m_revealed.clear();
  m_revealedIds.clear();
  // A hidden kind's symbol or value under the pointer is gone with it.
  const SketchOverlay::Hit hit = m_cursorValid ? m_overlay->hitTest(m_cursor) : SketchOverlay::Hit();
  if (hit.id != m_hoverAnnotation && !m_hoverAnnotation.isEmpty()) {
    m_hoverAnnotation.clear();
  }
  m_overlay->update();
}

void SketchController::toggleAnnotations() {
  if (!isActive()) {
    return;
  }
  const AnnotationDisplay next = toggledAnnotations(AnnotationDisplay{m_showDimensions, m_showConstraints});
  qDebug().noquote() << QStringLiteral("Sketch dimensions and constraints %1")
                            .arg(next.dimensions ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (next.dimensions != m_showDimensions) {
    setShowDimensions(next.dimensions);
  }
  if (next.constraints != m_showConstraints) {
    setShowConstraints(next.constraints);
  }
}

} // namespace mitcad::sketch
