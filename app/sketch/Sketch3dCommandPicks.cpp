// SPDX-License-Identifier: MIT
// A 3D sketch's points picked for a command's panel with the sketch's own
// snaps (mitcad#6144, app/COMMANDS.md "Move/Copy in a 3D sketch"): the
// Origin Point and Target Point of Move/Copy's Point to Point, as the planar
// sketch picks its own (SketchCommandPicks.cpp).

#include "Sketch3dController.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <vector>

#include <QCoreApplication>
#include <QLineF>
#include <QMouseEvent>
#include <QtLogging>

#include <BRepAdaptor_Curve.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_Curve.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "Sketch3dMove.hpp"
#include "SketchController.hpp"

namespace mitcad::sketch {
namespace {

constexpr double kPanelSnapPixels = 10.0; // the reach of the drawing tools' snaps
constexpr double kPanelDragPixels = 4.0;  // a press moved less than this is a click

// Whether a picked item is the source a snap names.
bool isSourceOf(const SelectionItem& item, const QJsonObject& source) {
  switch (item.kind) {
  case SelectKind::Edge:
    return source.value(QStringLiteral("body")).toString() == item.owner &&
           source.value(QStringLiteral("edge")).toString() == item.name;
  case SelectKind::SketchCurve:
    return source.value(QStringLiteral("sketch")).toString() == item.owner &&
           source.value(QStringLiteral("curve")).toString() == item.name;
  default:
    return false;
  }
}

// The place on an edge a snap found on its polyline: the point halfway
// along it for a middle, else the nearest one.
std::optional<gp_Pnt> placeOn(const TopoDS_Edge& edge, const gp_Pnt& about, bool middle) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  if (middle) {
    const BRepAdaptor_Curve curve(edge);
    const GCPnts_AbscissaPoint half(curve, GCPnts_AbscissaPoint::Length(curve) / 2.0, curve.FirstParameter());
    return half.IsDone() ? std::optional<gp_Pnt>(curve.Value(half.Parameter())) : std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return std::nullopt;
  }
  const GeomAPI_ProjectPointOnCurve projected(about, curve, first, last);
  return projected.NbPoints() > 0 ? std::optional<gp_Pnt>(projected.NearestPoint()) : std::nullopt;
}

} // namespace

Xyz Sketch3dController::exactPlace(const SnapTarget& snap) {
  const bool middle = snap.kind == SnapKind::Midpoint;
  // The sketch's own middles are computed; points, the origin and a face
  // under the pointer are where they are.
  if ((!middle || snap.own) && snap.kind != SnapKind::OnCurve && snap.kind != SnapKind::OnEdge) {
    return snap.at;
  }
  std::vector<SelectionItem> items;
  if (snap.own) {
    if (const Sketch3dCurve* curve = m_model.curve(snap.curve)) {
      items.push_back({SelectKind::SketchCurve, m_uid, curve->id, curve->type, m_host.sketchOccurrence(m_uid)});
    }
  } else {
    const QJsonObject source = snap.source.toObject();
    for (const SelectionItem& item : m_viewer.itemsAt(m_pointer)) {
      if (isSourceOf(item, source)) {
        items.push_back(item);
      }
    }
  }
  const gp_Pnt about = designPoint(snap.at);
  std::optional<gp_Pnt> best;
  double nearest = std::numeric_limits<double>::max();
  for (const SelectionItem& item : items) {
    try {
      const TopoDS_Shape shape = m_host.itemShape(item);
      if (shape.IsNull()) {
        continue;
      }
      for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
        const std::optional<gp_Pnt> place = placeOn(TopoDS::Edge(edges.Current()), about, middle);
        if (place && place->Distance(about) < nearest) {
          nearest = place->Distance(about);
          best = place;
        }
      }
    } catch (const Standard_Failure&) {
      continue; // the place on its polyline
    }
  }
  return best ? localPoint(*best) : snap.at;
}

void Sketch3dController::setPaused(bool paused) {
  m_paused = paused;
  endPanelSnap();
}

std::vector<Xyz> Sketch3dController::panelPicks() const {
  std::vector<Xyz> places;
  for (const QString& pick : m_host.sketchSnapPicks()) {
    if (const auto at = pickPlace3(m_model, pick)) {
      places.push_back(*at);
    }
  }
  return places;
}

void Sketch3dController::endPanelSnap() {
  m_panelPressed = false;
  if (!m_panelSnap) {
    return;
  }
  m_panelSnap.reset();
  m_viewer.setSketchSnapping(false);
  paintSnap(SnapTarget());
  updateOverlay();
}

void Sketch3dController::updatePanelSnap() {
  std::vector<SnapTarget> candidates =
      m_pointerInView ? snapCandidates(m_pointer, Xyz{}, std::nullopt) : std::vector<SnapTarget>();
  // Not what the command's own preview made (mitcad#6690), which the next
  // preview takes back.
  candidates.erase(std::remove_if(candidates.begin(), candidates.end(),
                                  [this](const SnapTarget& target) {
                                    const QString id = target.point.isEmpty() ? target.curve : target.point;
                                    return target.own && !id.isEmpty() && m_host.sketchItemPreviewed(id);
                                  }),
                   candidates.end());
  dropUncheckedSnaps(candidates); // mitcad#8194
  const std::optional<SnapTarget> snap =
      m_pointerInView ? chooseSnap(candidates, kPanelSnapPixels) : std::nullopt;
  const QString before = m_panelSnap ? snapDetail(*m_panelSnap) : QString();
  const QString now = snap ? snapDetail(*snap) : QString();
  m_panelSnap = snap;
  m_viewer.setSketchSnapping(snap.has_value());
  if (now != before && !now.isEmpty()) {
    toolLog(QStringLiteral("3D sketch command snap: %1").arg(now));
  }
  paintSnap(snap.value_or(SnapTarget())); // its source painted
  updateOverlay();
}

bool Sketch3dController::panelSnapPick(QEvent* event) {
  if (m_forwarding) {
    return false;
  }
  if (!m_host.sketchSnapsPickable()) {
    endPanelSnap();
    return false;
  }
  const QEvent::Type type = event->type();
  if (type == QEvent::Leave) {
    m_pointerInView = false;
    updatePanelSnap(); // nothing where the pointer left
    return false;
  }
  if (type != QEvent::MouseMove && type != QEvent::MouseButtonPress && type != QEvent::MouseButtonRelease &&
      type != QEvent::MouseButtonDblClick) {
    return false;
  }
  const auto* e = static_cast<const QMouseEvent*>(event);
  const auto snapAt = [this](const QPointF& position) {
    m_pointer = position;
    m_pointerInView = !m_viewer.isCovered(position);
    updatePanelSnap();
  };
  switch (type) {
  case QEvent::MouseButtonPress:
    if (e->button() != Qt::LeftButton || m_viewer.isOnOrientationCube(e->position())) {
      return false;
    }
    m_panelPressed = true;
    m_panelPress = e->position();
    snapAt(e->position());
    return true;
  case QEvent::MouseMove:
    if (m_panelPressed && (e->buttons() & Qt::LeftButton) != 0 &&
        QLineF(e->position(), m_panelPress).length() > kPanelDragPixels) {
      // A drag from the press: the view's (a window, an orbit), from where
      // it was pressed.
      m_panelPressed = false;
      QMouseEvent press(QEvent::MouseButtonPress, m_panelPress, m_viewer.mapToGlobal(m_panelPress), Qt::LeftButton,
                        Qt::LeftButton, e->modifiers());
      m_forwarding = true;
      QCoreApplication::sendEvent(&m_viewer, &press);
      m_forwarding = false;
      return false;
    }
    if ((e->buttons() & (Qt::MiddleButton | Qt::RightButton)) == 0) {
      snapAt(e->position());
    }
    return false;
  case QEvent::MouseButtonRelease: {
    if (e->button() != Qt::LeftButton || !m_panelPressed) {
      return false;
    }
    m_panelPressed = false;
    snapAt(e->position());
    if (!m_panelSnap) {
      m_host.showHint(tr("Nothing to snap to there: click a point, an end, a middle, a center, an edge or the "
                         "origin."));
      return true;
    }
    const SnapTarget snap = *m_panelSnap;
    // A point of the sketch where it snapped to one, else the place.
    SelectionItem item;
    item.kind = SelectKind::SketchPoint;
    item.owner = m_uid;
    item.occurrence = m_host.sketchOccurrence(m_uid);
    item.name = m_model.point(snap.point) != nullptr ? snap.point : placePick3(exactPlace(snap));
    // For UI tests: what the click picked and what it snapped to.
    toolLog(QStringLiteral("3D sketch point picked for the command: %1, %2").arg(item.name, snapDetail(snap)));
    // The view's picks of earlier clicks first (mitcad#488).
    m_host.deliverPendingPicks();
    m_host.pick({item}, e->modifiers());
    updateOverlay();
    return true;
  }
  case QEvent::MouseButtonDblClick:
    // The second press of two quick clicks picks nothing more.
    return e->button() == Qt::LeftButton && !m_viewer.isOnOrientationCube(e->position());
  default:
    return false;
  }
}

} // namespace mitcad::sketch
