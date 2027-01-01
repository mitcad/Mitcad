// SPDX-License-Identifier: MIT
// The Object snap menu's choices in a 2D sketch (mitcad#8194,
// SnapChoices.hpp, app/command-notes/sketch-object-snap-menu.md): which object
// snaps run at its point prompts until the edit ends, and the actions for the
// next point. An action that picks points first (Temporary Track Point, From,
// Mid Between 2 Points) takes those clicks before the tool sees them; the
// tool then gets one place, in its preview as in its click, and the action
// ends once the tool took it. A click the tool refuses keeps the action.
//
// Logs (for the UI tests): "Sketch object snap midpoint: off", "Sketch snap
// for the next point: From", "Sketch snap From: first point at (0, 0),
// origin", "Sketch snap From: point placed", "Sketch snap From: dropped (Esc)".
#include "SketchController.hpp"

#include <algorithm>
#include <cmath>

#include <QApplication>
#include <QCursor>
#include <QDebug>
#include <QWidget>

#include "../OcctViewer.hpp"
#include "SketchOverlay.hpp"
#include "SketchTool.hpp"
#include "ToolSupport.hpp"

namespace mitcad::sketch {
namespace {

const QString kOffsetX = QStringLiteral("once_x");
const QString kOffsetY = QStringLiteral("once_y");

// The point a track point's guides are held by: what the pick snapped to, by
// the ids the alignment guides use; empty for a place of no point.
QString trackSource(const SketchModel& model, const Snap& pick) {
  if (pick.kind == Snap::Kind::Origin) {
    return pick.point.isEmpty() ? originPick() : pick.point;
  }
  if (const QString middle = SketchModel::midpointId(pick.curve);
      pick.kind == Snap::Kind::Midpoint && model.isMidpoint(middle)) {
    return middle;
  }
  if (pick.atPoint()) {
    return pick.point;
  }
  return QString();
}

} // namespace

bool SketchController::objectSnapRuns(const QString& kind) const {
  return m_once.action != SnapOnce::None && objectSnapChecked(kind);
}

bool SketchController::objectSnapChecked(const QString& kind) const {
  return m_snapChoices.runs(kind, kind != QLatin1String("extension") || m_extensionSnap);
}

std::optional<SnapPrompt> SketchController::snapPrompt() const {
  if (!isActive() || isDrawingSketch() || m_editor != nullptr || m_dragging) {
    return std::nullopt;
  }
  const bool drawing = !m_paused && m_tool != nullptr && m_tool->snaps() && !m_tool->picksCurve();
  if (!drawing && !(m_paused && m_host.sketchSnapsPickable())) {
    return std::nullopt;
  }
  SnapPrompt prompt;
  prompt.without.insert(QStringLiteral("apparent_intersection"),
                        tr("The curves of a 2D sketch lie in one plane: Intersection finds where they meet"));
  prompt.without.insert(QStringLiteral("insertion"), tr("The points of a sketch do not snap to insertion points"));
  const QStringList inferred = drawing ? m_tool->infersSnaps() : QStringList();
  for (const QString& kind :
       {QStringLiteral("tangent"), QStringLiteral("perpendicular"), QStringLiteral("parallel")}) {
    if (!inferred.contains(kind)) {
      prompt.without.insert(kind, drawing ? tr("%1 infers no such direction").arg(m_tool->name())
                                          : tr("Only for a drawing tool that infers this direction, such as Line"));
    }
  }
  if (!drawing) {
    prompt.without.insert(QStringLiteral("extension"), tr("Only for a drawing tool's point"));
    prompt.onceWhy = tr("Only for a drawing tool's point");
  }
  for (const QString& kind : objectSnapKinds()) {
    if (objectSnapChecked(kind)) {
      prompt.running << kind;
    }
  }
  return prompt;
}

void SketchController::setObjectSnap(const QString& kind, bool on) {
  m_snapChoices.set(kind, on);
  qDebug().noquote() << QStringLiteral("Sketch object snap %1: %2")
                            .arg(kind, on ? QStringLiteral("on") : QStringLiteral("off"));
  if (kind == QLatin1String("extension") && !on) {
    releaseAcquired(QStringLiteral("Extension unchecked"));
  }
}

void SketchController::startSnapOnce(SnapOnce action) {
  if (!m_tool || !m_tool->snaps() || m_tool->picksCurve()) {
    return;
  }
  dropSnapOnce(QLatin1String("another chosen"));
  m_once.action = action;
  qDebug().noquote() << QStringLiteral("Sketch snap for the next point: %1").arg(QLatin1String(snapOnceName(action)));
  showSnapOnceHint();
}

void SketchController::resnap() {
  if (!isActive()) {
    return;
  }
  // The menu took the pointer from the view, and no move tells that it is
  // back.
  QWidget& view = m_viewer.viewWidget();
  const QPoint global = QCursor::pos();
  const QPointF at = QApplication::widgetAt(global) == &view ? QPointF(view.mapFromGlobal(global)) : m_cursor;
  if (m_paused) {
    if (m_host.sketchSnapsPickable()) {
      if (const auto raw = sketchAt(at); raw && !leftOut(*raw)) {
        m_cursor = at;
        m_cursorValid = true;
        m_snap = commandSnap(*raw, at, {}, true);
        m_snapPicking = true;
      }
    }
  } else if (m_tool) {
    updateCursor(at);
    if (m_cursorValid) {
      moveTool();
    }
    placeFields();
  }
  m_overlay->update();
}

bool SketchController::snapOncePicks() const {
  return (m_once.action == SnapOnce::Track || m_once.action == SnapOnce::From || m_once.action == SnapOnce::Middle) &&
         !m_once.first;
}

void SketchController::showSnapOnceHint() {
  QString text;
  switch (m_once.action) {
  case SnapOnce::Off:
    return;
  case SnapOnce::None:
    text = tr("None: click the next point; no object snap takes it.");
    break;
  case SnapOnce::Track:
    text = m_once.first ? tr("Temporary Track Point: click the next point, level or plumb with the point picked.")
                        : tr("Temporary Track Point: click the point to track from.");
    break;
  case SnapOnce::From:
    text = m_once.first
               ? tr("From: click the next point, or type its offset from the base point (Tab: Y) and press Enter.")
               : tr("From: click the base point.");
    break;
  case SnapOnce::Middle:
    text = m_once.first ? tr("Mid Between 2 Points: click the second point.")
                        : tr("Mid Between 2 Points: click the first point.");
    break;
  }
  m_once.hinted = true;
  m_host.showHint(tr("%1 Esc drops it.").arg(text));
}

void SketchController::trackSnapOnce(SnapSettings& settings) const {
  if (m_once.action == SnapOnce::Track && m_once.first) {
    settings.track = m_once.first->at;
    settings.trackId = trackSource(m_model, *m_once.first);
  }
}

void SketchController::applySnapOnce(const V2& raw, double gridStep) {
  m_once.pick.reset();
  if (!m_once.first || m_once.action == SnapOnce::Track) {
    return;
  }
  if (m_once.action == SnapOnce::Middle) {
    m_once.pick = m_snap;
    m_once.place = (m_once.first->at + m_snap.at) * 0.5;
  } else {
    m_once.offset = raw - m_once.first->at;
    if (m_gridSnap && gridStep > 0.0) {
      m_once.offset = {std::round(m_once.offset.x / gridStep) * gridStep + 0.0,
                       std::round(m_once.offset.y / gridStep) * gridStep + 0.0};
    }
    placeSnapOnceOffset();
  }
  const QPointF screen = m_snap.screen;
  m_snap = Snap();
  m_snap.kind = Snap::Kind::Placed;
  m_snap.at = m_once.place;
  m_snap.screen = screen;
}

void SketchController::placeSnapOnceOffset() {
  const V2 offset{fieldValue(kOffsetX).value_or(m_once.offset.x), fieldValue(kOffsetY).value_or(m_once.offset.y)};
  m_once.place = m_once.first->at + offset;
  setLive(kOffsetX, offset.x);
  setLive(kOffsetY, offset.y);
}

bool SketchController::takeSnapOncePick() {
  if (!snapOncePicks()) {
    return false;
  }
  m_once.first = m_snap;
  qDebug().noquote() << QStringLiteral("Sketch snap %1: first point at %2, %3")
                            .arg(QLatin1String(snapOnceName(m_once.action)), text(m_snap.at), m_snap.describe());
  if (m_once.action == SnapOnce::From) {
    showSnapOnceFields();
  }
  showSnapOnceHint();
  updateCursor(m_cursor);
  if (m_cursorValid) {
    moveTool();
  }
  placeFields();
  return true;
}

void SketchController::showSnapOnceFields() {
  m_once.fields.clear();
  m_once.typed.clear();
  QVector<FieldSpec> shown{FieldSpec(kOffsetX, tr("X Offset")), FieldSpec(kOffsetY, tr("Y Offset"))};
  const QVector<Field> before = m_fields;
  for (const Field& field : before) {
    m_once.fields.append(field.spec);
    if (!field.spec.placesPoint) {
      shown.append(field.spec);
    } else if (field.typed && field.edit) {
      m_once.typed.insert(field.spec.id, field.edit->text());
    }
  }
  m_once.ownFields = true;
  setFields(shown);
  keepFields(before);
}

void SketchController::keepFields(const QVector<Field>& before) {
  // Their boxes are deleted later and still have their texts.
  for (const Field& field : before) {
    const int i = fieldIndex(field.spec.id);
    if (i < 0 || field.spec.placesPoint || !field.edit || !m_fields[i].edit) {
      continue;
    }
    if (field.typed) {
      setFieldText(field.spec.id, field.edit->text());
    } else {
      m_fields[i].edit->setText(field.edit->text()); // the tool's own value
    }
  }
}

void SketchController::restoreToolFields(bool withTyped) {
  if (!m_once.ownFields) {
    return;
  }
  m_once.ownFields = false;
  const QVector<Field> before = m_fields;
  setFields(m_once.fields);
  keepFields(before);
  if (withTyped) {
    for (auto it = m_once.typed.cbegin(); it != m_once.typed.cend(); ++it) {
      setFieldText(it.key(), it.value());
    }
  }
}

bool SketchController::snapOnceRefused() {
  if (!m_once.ownFields) {
    return false;
  }
  const bool wrong =
      std::any_of(m_fields.cbegin(), m_fields.cend(), [](const Field& field) {
        return (field.spec.id == kOffsetX || field.spec.id == kOffsetY) && field.typed && !field.valid;
      });
  if (wrong) {
    error(tr("From: the offset typed is not a length."));
  }
  return wrong;
}

bool SketchController::confirmSnapOnce() {
  if (!m_tool || !m_once.ownFields || m_once.action != SnapOnce::From) {
    return false;
  }
  if (snapOnceRefused()) {
    return true;
  }
  if (!typed(kOffsetX) && !typed(kOffsetY)) {
    showSnapOnceHint(); // Enter with nothing typed: the point is clicked
    return true;
  }
  placeSnapOnceOffset();
  Snap placed;
  placed.kind = Snap::Kind::Placed;
  placed.at = m_once.place;
  placed.screen = toScreen(placed.at);
  m_snap = placed;
  const ToolProgress before = toolProgress();
  restoreToolFields(false);
  m_tool->press(placed);
  if (m_tool) {
    m_tool->release(placed);
  }
  releaseAlignPointsAfter(before, false);
  settleSnapOnce(before);
  placeFields();
  return true;
}

void SketchController::settleSnapOnce(const ToolProgress& before) {
  if (m_once.action == SnapOnce::Off || snapOncePicks()) {
    return;
  }
  if (!pointTaken(before)) {
    if (m_once.action == SnapOnce::From && !m_once.ownFields && m_tool) {
      showSnapOnceFields(); // refused: the offset is asked again
    }
    return;
  }
  qDebug().noquote() << QStringLiteral("Sketch snap %1: point placed").arg(QLatin1String(snapOnceName(m_once.action)));
  endSnapOnce();
}

void SketchController::endSnapOnce() {
  const bool hinted = m_once.hinted;
  m_once = Once();
  if (hinted && m_tool && !m_toolPrompt.isEmpty()) {
    hint(m_toolPrompt); // the tool's own prompt again
  }
}

bool SketchController::dropSnapOnce(QLatin1String why) {
  if (m_once.action == SnapOnce::Off) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Sketch snap %1: dropped (%2)")
                            .arg(QLatin1String(snapOnceName(m_once.action)), why);
  restoreToolFields(true);
  endSnapOnce();
  return true;
}

std::vector<Snap> SketchController::snapOnceMarks() const {
  std::vector<Snap> marks;
  if (m_once.first) {
    marks.push_back(*m_once.first);
    if (m_once.pick && m_cursorValid) {
      marks.push_back(*m_once.pick);
    }
  }
  return marks;
}

} // namespace mitcad::sketch
