// SPDX-License-Identifier: MIT
// The Object snap menu's choices in a 3D sketch (mitcad#8194,
// SnapChoices.hpp, app/command-notes/sketch-object-snap-menu.md): which object
// snaps run at its point prompts until the edit ends, and the actions for the
// next point, as in the 2D sketch (SketchSnapChoices.cpp). The clicks that
// pick an action's first point are not the tool's; the place it then gives is
// the preview's, the hint's and the click's alike, and the action ends once
// the tool took it.
//
// Logs (for the UI tests): "3D sketch object snap midpoint: off", "3D sketch
// snap for the next point: From", "3D sketch snap From: first point at …",
// "3D sketch snap From: point placed", "3D sketch snap From: dropped (Esc)".
#include "Sketch3dController.hpp"

#include <algorithm>
#include <cmath>

#include <QApplication>
#include <QCursor>
#include <QLineF>

#include "../OcctViewer.hpp"
#include "SketchController.hpp"

namespace mitcad::sketch {
namespace {

// A place for the log.
QString placeText(const Xyz& at) {
  const auto number = [](double v) { return QString::number(std::abs(v) < 5e-7 ? 0.0 : v, 'f', 4); };
  return QStringLiteral("(%1, %2, %3)").arg(number(at[0]), number(at[1]), number(at[2]));
}

} // namespace

bool Sketch3dController::asksPoint() const {
  if (!toolActive() || !m_model.hasFrame || m_tool == Sketch3dTool::Fillet || isCutTool(m_tool) || m_pickingNormal ||
      m_pickingFaceLimit || m_rotation.active) {
    return false;
  }
  // A Tangent Arc's first click picks the curve it continues.
  return m_tool != Sketch3dTool::ArcTangent || !m_chainPoint.isEmpty() || drawsLeadLine();
}

std::optional<SnapPrompt> Sketch3dController::snapPrompt() const {
  const bool drawing = asksPoint();
  if (!isActive() || (!drawing && (toolActive() || !m_host.sketchSnapsPickable()))) {
    return std::nullopt;
  }
  SnapPrompt prompt;
  const QString noCrossings = tr("A 3D sketch has no snap to where curves cross");
  prompt.without = {
      {QStringLiteral("intersection"), noCrossings},
      {QStringLiteral("apparent_intersection"), noCrossings},
      {QStringLiteral("extension"), tr("A 3D sketch has no snap to the extension of a curve")},
      {QStringLiteral("quadrant"), tr("A 3D sketch has no snap to the quadrants of a circle")},
      {QStringLiteral("tangent"), tr("The tools of a 3D sketch infer no such direction")},
      {QStringLiteral("perpendicular"), tr("The tools of a 3D sketch infer no such direction")},
      {QStringLiteral("parallel"), tr("The tools of a 3D sketch infer no such direction")},
      {QStringLiteral("insertion"), tr("The points of a sketch do not snap to insertion points")},
  };
  if (!drawing) {
    prompt.onceWhy = tr("Only for a drawing tool's point");
  }
  for (const QString& kind : objectSnapKinds()) {
    if (m_snapChoices.runs(kind)) {
      prompt.running << kind;
    }
  }
  return prompt;
}

void Sketch3dController::setObjectSnap(const QString& kind, bool on) {
  m_snapChoices.set(kind, on);
  toolLog(QStringLiteral("3D sketch object snap %1: %2").arg(kind, on ? QStringLiteral("on") : QStringLiteral("off")));
}

void Sketch3dController::startSnapOnce(SnapOnce action) {
  if (!asksPoint()) {
    return;
  }
  dropSnapOnce(QStringLiteral("another chosen"));
  m_once.action = action;
  toolLog(QStringLiteral("3D sketch snap for the next point: %1").arg(QLatin1String(snapOnceName(action))));
  emit toolStateChanged(); // the hint
}

void Sketch3dController::resnap() {
  if (!isActive()) {
    return;
  }
  // The menu took the pointer from the view, and no move tells that it is
  // back.
  const QPoint global = QCursor::pos();
  if (QApplication::widgetAt(global) == &m_viewer) {
    m_pointer = m_viewer.mapFromGlobal(global);
    m_hasPointer = true;
    m_pointerInView = !m_viewer.isCovered(m_pointer);
  }
  if (toolActive()) {
    updateHover();
  } else if (m_host.sketchSnapsPickable()) {
    updatePanelSnap();
  }
}

void Sketch3dController::dropUncheckedSnaps(std::vector<SnapTarget>& candidates) const {
  const QSet<QString> off = m_snapChoices.off(m_once.action == SnapOnce::None);
  if (off.isEmpty()) {
    return;
  }
  candidates.erase(std::remove_if(candidates.begin(), candidates.end(),
                                  [this, &off](const SnapTarget& target) {
                                    // A Line kept on a face needs it.
                                    const bool needed = target.kind == SnapKind::OnFace && m_faceLimit.has_value();
                                    return !needed && !snapRuns(target, off);
                                  }),
                   candidates.end());
}

bool Sketch3dController::snapOncePicks() const {
  return (m_once.action == SnapOnce::Track || m_once.action == SnapOnce::From || m_once.action == SnapOnce::Middle) &&
         !m_once.first;
}

bool Sketch3dController::snapOnceOffsets() const { return m_once.action == SnapOnce::From && m_once.first.has_value(); }

void Sketch3dController::addTrackCandidates(const std::optional<Ray3>& ray, std::vector<SnapTarget>& candidates) const {
  if (m_once.action != SnapOnce::Track || !m_once.first || !ray || !m_pointerInView) {
    return;
  }
  const Placement placing = toolPlacement();
  for (const Axis3 axis : {Axis3::X, Axis3::Y, Axis3::Z}) {
    if (const auto at = onLine(*ray, m_once.first->at, placementAxis(placing, axis))) {
      SnapTarget guide;
      guide.kind = SnapKind::Guide;
      guide.at = *at;
      guide.what = axisLabel(axis);
      guide.pixels = QLineF(onScreen(*at), m_pointer).length();
      candidates.push_back(guide);
    }
  }
}

void Sketch3dController::applySnapOnce(const std::optional<Ray3>& ray, std::optional<Xyz>& at) {
  m_once.pick.reset();
  if (!m_once.first || m_once.action == SnapOnce::Track) {
    return;
  }
  if (m_once.action == SnapOnce::Middle) {
    if (!at) {
      return;
    }
    m_once.pick = at;
    at = scaled(add(m_once.first->at, *at), 0.5);
  } else {
    // On the active plane through the base point, then the typed offsets
    // along the manipulator's axes.
    const auto placed = ray ? placePoint(*ray, m_once.first->at, toolPlacement()) : std::nullopt;
    const bool typed = std::any_of(m_once.offsets.begin(), m_once.offsets.end(),
                                   [](const TypedValue& value) { return value.edited; });
    if (!placed && !typed) {
      at.reset();
      return;
    }
    m_once.offset = placed ? inFrame(m_place.frame, sub(*placed, m_once.first->at)) : Xyz{};
    for (std::size_t k = 0; k < 3; ++k) {
      if (m_once.offsets[k].edited && m_once.offsets[k].valid) {
        m_once.offset[k] = m_once.offsets[k].value;
      }
    }
    at = add(m_once.first->at, outOfFrame(m_place.frame, m_once.offset));
  }
  m_hoverSnap = SnapTarget();
  m_hoverSnap.kind = SnapKind::Placed;
  m_hoverSnap.at = *at;
}

bool Sketch3dController::takeSnapOncePick() {
  if (!snapOncePicks()) {
    return false;
  }
  PlacedPoint first;
  first.at = *m_hoverAt;
  first.snap = m_hoverSnap;
  m_once.first = first;
  if (m_once.action == SnapOnce::From) {
    m_input.clearAll(); // the offsets asked now are the base point's
    m_focusField.clear();
  }
  const QString snap = snapDetail(first.snap);
  toolLog(QStringLiteral("3D sketch snap %1: first point at %2, %3")
              .arg(QLatin1String(snapOnceName(m_once.action)), placeText(first.at),
                   snap.isEmpty() ? QStringLiteral("free") : snap));
  updateHover();
  return true;
}

void Sketch3dController::settleSnapOnce(const OnceProgress& before) {
  if (m_once.action == SnapOnce::Off || snapOncePicks()) {
    return;
  }
  const bool taken = m_tool == Sketch3dTool::Text || m_pending.size() > before.pending ||
                     m_chainPoint != before.chain || undoDepth() != before.undo;
  if (!taken) {
    return; // refused: the action asks again
  }
  toolLog(QStringLiteral("3D sketch snap %1: point placed").arg(QLatin1String(snapOnceName(m_once.action))));
  m_once = Once();
  updateHover();
  emit toolStateChanged();
}

bool Sketch3dController::dropSnapOnce(const QString& why) {
  if (m_once.action == SnapOnce::Off) {
    return false;
  }
  toolLog(QStringLiteral("3D sketch snap %1: dropped (%2)").arg(QLatin1String(snapOnceName(m_once.action)), why));
  m_once = Once();
  return true;
}

QString Sketch3dController::snapOnceHint() const {
  switch (m_once.action) {
  case SnapOnce::None:
    return tr("None: click the next point; no object snap takes it.");
  case SnapOnce::Track:
    return m_once.first ? tr("Temporary Track Point: click the next point, along X, Y or Z from the point picked.")
                        : tr("Temporary Track Point: click the point to track from.");
  case SnapOnce::From:
    return m_once.first ? tr("From: click the next point, or type its offsets from the base point and press Enter.")
                        : tr("From: click the base point.");
  case SnapOnce::Middle:
    return m_once.first ? tr("Mid Between 2 Points: click the second point.")
                        : tr("Mid Between 2 Points: click the first point.");
  case SnapOnce::Off:
    break;
  }
  return QString();
}

void Sketch3dController::addSnapOncePreview(Sketch3dPreview& out) const {
  if (!m_once.first) {
    return;
  }
  out.placed.push_back(m_once.first->at);
  if (m_once.pick) {
    out.placed.push_back(*m_once.pick);
  }
  if (m_hoverAt) {
    Sketch3dPreview::Path line;
    line.style = Sketch3dPreview::Style::Guide;
    line.points = {m_once.first->at, m_once.pick.value_or(*m_hoverAt)};
    out.paths.push_back(line);
  }
}

} // namespace mitcad::sketch
