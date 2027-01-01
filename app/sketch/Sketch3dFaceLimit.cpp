// SPDX-License-Identifier: MIT
// Limit to Face of a 3D sketch's Line (mitcad#8106,
// app/command-notes/3d-curves-menus.md): the face picked, and why a line does
// not lie on it. Nothing of it is stored: it holds while the tool is on.

#include "Sketch3dController.hpp"

#include <array>
#include <optional>

#include <Standard_Failure.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/segment_on_face.hpp"

#include "../OcctViewer.hpp"
#include "SketchController.hpp"

namespace mitcad::sketch {

void Sketch3dController::startFaceLimitPick() {
  if (!offersFaceLimit()) {
    return;
  }
  m_pickingFaceLimit = true;
  toolLog(QStringLiteral("3D sketch Line: picking the face it is limited to"));
  emit toolChanged(); // faces only can be picked now
  updateHover();
  emit toolStateChanged();
}

void Sketch3dController::clearFaceLimit() {
  const bool picking = m_pickingFaceLimit;
  m_pickingFaceLimit = false;
  m_faceLimit.reset();
  toolLog(QStringLiteral("3D sketch Line: limited to no face"));
  if (picking) {
    emit toolChanged(); // the pick filter goes back
  }
  updateHover();
  emit toolStateChanged();
}

QString Sketch3dController::faceLimitText() const {
  if (m_pickingFaceLimit) {
    return tr("click a face");
  }
  return m_faceLimit ? m_faceLimit->words : QString();
}

void Sketch3dController::pickFaceLimit() {
  for (const SelectionItem& item : m_viewer.itemsAt(m_pointer)) {
    if (item.kind != SelectKind::Face) {
      continue;
    }
    TopoDS_Shape shape;
    try {
      shape = m_host.itemShape(item);
    } catch (const Standard_Failure&) {
      continue;
    }
    if (shape.IsNull()) {
      continue;
    }
    FaceLimit limit;
    limit.item = item;
    limit.shape = shape;
    limit.words = snapSourceWords(
        withOccurrence({{QStringLiteral("body"), item.owner}, {QStringLiteral("face"), item.name}}, item),
        m_hooks.names);
    m_faceLimit = limit;
    m_pickingFaceLimit = false;
    toolLog(QStringLiteral("3D sketch Line: limited to face %1 of %2").arg(item.name, sourceOwnerText(item)));
    emit toolChanged(); // the pick filter goes back
    updateHover();
    emit toolStateChanged();
    return;
  }
  m_host.showHint(tr("Click the face that the line must stay on."));
  toolLog(QStringLiteral("3D sketch Line: no face under the pointer at %1,%2")
              .arg(qRound(m_pointer.x()))
              .arg(qRound(m_pointer.y())));
}

QString Sketch3dController::faceLimitProblem(const Xyz& at) const {
  if (!m_faceLimit || m_pickingFaceLimit || m_tool != Sketch3dTool::Line) {
    return QString();
  }
  const auto on = [this](const Xyz& a, const Xyz& b) {
    return geometry::segment_on_face(m_faceLimit->shape, designPoint(a), designPoint(b));
  };
  const bool started = !m_pending.empty() || !m_chainPoint.isEmpty();
  const Xyz from = started ? fromPoint().at : at;
  const std::array<Xyz, 2> ends = started ? extendedLine(from, at, m_input) : std::array<Xyz, 2>{at, at};
  const std::optional<bool> whole = on(ends[0], ends[1]);
  if (!whole) {
    return tr("The line cannot be checked against this face. Choose another face or turn Limit to Face off.");
  }
  if (*whole) {
    return QString();
  }
  if (started && !on(from, from).value_or(false)) {
    return tr("The line's start is not on the face that the line is limited to. Press Esc to pick it again, or turn "
              "Limit to Face off.");
  }
  if (!on(at, at).value_or(false)) {
    return tr("This point is not on the face that the line is limited to.");
  }
  if (!on(from, at).value_or(false)) {
    return tr("A straight line between these points leaves the face that it is limited to.");
  }
  return tr("The line's extensions run past the face that it is limited to. Shorten them or turn Limit to Face off.");
}

} // namespace mitcad::sketch
