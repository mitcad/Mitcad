// SPDX-License-Identifier: MIT
// The constraints and dimensions of the curve or point the pointer rests
// on, shown and highlighted (mitcad#3205, GitHub mitcad/Mitcad#782), and
// the Sketch shortcut that shows or hides the constraints and dimensions
// together: SketchController's part (HoverReveal.hpp has the model's).
// And the step list's reveal of a hidden constraint (mitcad#3647).
#include "SketchController.hpp"

#include <algorithm>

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
  // Another one is a new rest, one already shown none. A revealed symbol
  // or value under the pointer is no rest on the curve or point it lies
  // over, which the view's pick hovers there (mitcad#3707): that one takes
  // over only once the pointer rests on it away from them.
  // A crowded row's compact mark under the pointer (mitcad#4575) is a rest
  // on its row's point or curve that also reveals the row's symbols, until
  // they are all shown.
  const bool idle = !m_tool && !m_pressed && !m_dragging && !m_paused;
  const bool mark = idle && !m_pointerOut && !m_pointerRow.isEmpty() &&
                    !std::all_of(m_pointerRowMembers.begin(), m_pointerRowMembers.end(),
                                 [this](const QString& id) { return annotationRevealed(id); });
  const bool geometry = !mark && !m_hover.isEmpty() && idle && !onRevealedAnnotation() &&
                        (m_model.curve(m_hover) != nullptr || m_model.point(m_hover) != nullptr);
  const QString candidate = mark ? m_pointerRow : geometry && m_hover != m_revealed ? m_hover : QString();
  const QStringList candidateMembers = mark ? m_pointerRowMembers : QStringList();
  if (!candidate.isEmpty()) {
    if (candidate != m_revealCandidate || candidateMembers != m_revealCandidateMembers || !m_revealTimer.isActive()) {
      m_revealCandidate = candidate;
      m_revealCandidateMembers = candidateMembers;
      m_revealTimer.start();
    }
  } else {
    m_revealCandidate.clear();
    m_revealCandidateMembers.clear();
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
  return m_hover == m_revealed || onRevealedAnnotation();
}

bool SketchController::onRevealedAnnotation() const {
  return !m_pointerOut && annotationRevealed(m_pointerAnnotation);
}

void SketchController::revealAtRest() {
  // Not while the pointer is on a revealed symbol or value, whatever the
  // view hovers under it (mitcad#3707).
  if (!isActive() || m_revealCandidate.isEmpty() || m_tool || m_pressed || m_dragging || m_paused) {
    return;
  }
  // A rest on a crowded row's compact mark (mitcad#4575): still on it.
  const QStringList members = m_revealCandidateMembers;
  if (members.isEmpty() ? m_revealCandidate != m_hover || onRevealedAnnotation()
                        : m_pointerOut || m_pointerRow != m_revealCandidate || m_pointerRowMembers != members) {
    return;
  }
  const QString entity = m_revealCandidate;
  m_revealCandidate.clear();
  m_revealCandidateMembers.clear();
  m_revealLinger.stop();
  m_revealed = entity;
  m_revealedIds = relatedAnnotations(m_model, entity);
  if (!members.isEmpty()) {
    // Its row's symbols, also those of another point at the same place.
    for (const QString& id : members) {
      m_revealedIds.insert(id);
    }
    qDebug().noquote() << QStringLiteral("Sketch compact row of %1 unfolded: %2").arg(entity, members.join(QLatin1Char(' ')));
  }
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
  m_revealCandidateMembers.clear();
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
    setHoverAnnotation(QString());
  }
  m_overlay->update();
}

// ---------------------------------------------------------------------------
// The step list's reveal of a hidden constraint (mitcad#3647, GitHub
// mitcad/Mitcad#1241)

void SketchController::setStepHover(const QString& constraint) {
  if (!isActive()) {
    return;
  }
  const QString id = m_model.constraint(constraint) != nullptr ? constraint : QString();
  if (id.isEmpty()) {
    // The pointer left it: it stays for the linger, so that the pointer
    // can go on to the symbol.
    if (!m_stepReveal.hovered.isEmpty() && !m_stepRevealLinger.isActive()) {
      m_stepRevealLinger.start();
    }
    return;
  }
  m_stepRevealLinger.stop();
  if (m_stepReveal.hovered == id) {
    return;
  }
  m_stepReveal.hovered = id;
  // Already selected (a click on its row before): kept by the selection too.
  followStepSelection();
  logStepReveal();
  m_overlay->update();
}

void SketchController::endStepHover() {
  if (m_stepReveal.hovered.isEmpty()) {
    return;
  }
  // The pointer on its symbol in the view holds it.
  if (!m_pointerOut && m_pointerAnnotation == m_stepReveal.hovered) {
    m_stepRevealLinger.start();
    return;
  }
  const QString was = m_stepReveal.hovered;
  m_stepReveal.hovered.clear();
  // Its symbol under the pointer is gone with it, unless still shown.
  if (m_hoverAnnotation == was && !m_showConstraints && !m_stepReveal.shows(was) && !annotationRevealed(was)) {
    setHoverAnnotation(QString());
  }
  logStepReveal();
  m_overlay->update();
}

void SketchController::followStepSelection() {
  if (!isActive()) {
    return;
  }
  QStringList constraints;
  for (const SelectionItem& item : m_host.selection()) {
    if (item.owner == m_uid && item.kind == SelectKind::SketchConstraint) {
      constraints << item.name;
    }
  }
  if (m_stepReveal.followSelection(constraints)) {
    logStepReveal();
    m_overlay->update();
  }
}

void SketchController::keepStepReveal() {
  if (m_stepReveal.empty()) {
    return;
  }
  QSet<QString> constraints;
  for (const ConstraintData& k : m_model.constraints) {
    constraints.insert(k.id);
  }
  if (m_stepReveal.keepOnly(constraints)) {
    if (m_stepReveal.hovered.isEmpty()) {
      m_stepRevealLinger.stop();
    }
    logStepReveal();
  }
}

void SketchController::logStepReveal() {
  const QString line = m_stepReveal.describe();
  // "none" only after something was revealed.
  if (line == (m_loggedStepReveal.isEmpty() ? QStringLiteral("none") : m_loggedStepReveal)) {
    return;
  }
  m_loggedStepReveal = m_stepReveal.empty() ? QString() : line;
  qDebug().noquote() << QStringLiteral("Sketch step reveal: %1").arg(line);
}

void SketchController::deleteStepConstraint(const QString& id) {
  SelectionItem item;
  if (!isActive() || m_model.constraint(id) == nullptr || !selectionItemOf(id, item)) {
    return;
  }
  // That constraint alone, whatever else was selected, then the sketch's
  // own Delete with its undo step.
  Selection only;
  only.append(item);
  m_host.setSelection(only);
  m_host.trigger(QStringLiteral("sketch.delete"));
}

void SketchController::toggleAnnotations() {
  if (!isActive()) {
    return;
  }
  const AnnotationDisplay next = toggledAnnotations(AnnotationDisplay{m_showDimensions, m_showConstraints});
  const auto word = [](bool shown) { return shown ? QStringLiteral("shown") : QStringLiteral("hidden"); };
  qDebug().noquote() << QStringLiteral("Sketch dimensions %1, constraints %2")
                            .arg(word(next.dimensions), word(next.constraints));
  if (next.dimensions != m_showDimensions) {
    setShowDimensions(next.dimensions);
  }
  if (next.constraints != m_showConstraints) {
    setShowConstraints(next.constraints);
  }
}

} // namespace mitcad::sketch
