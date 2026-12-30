// SPDX-License-Identifier: MIT
// Scene-aware navigation over live MCP (mitcad#3224, GitHub
// mitcad/Mitcad#934; docs/mcp.md "Scene-aware navigation"): what an
// external controller (a trackball's bridge process, a script, an agent)
// needs to orbit about what the user looks at and to drive the view while
// the user picks or sketches. ui_camera's `viewport` (the pointer in the
// view's normalized coordinates, the aspect, the focus) and its stream of
// poses (`motion`, view/CameraMotionView.cpp), the read-only ui_pick and
// ui_bounds, ui_state's sketch plane and rotation lock, and the camera
// resource mitcad://camera that the live server gives subscribed clients
// (mcp/LiveServer.cpp). None of it changes the model, the undo history, the
// selection or the hover.
#include "MainWindow.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <QApplication>
#include <QCursor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <Precision.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "OcctViewer.hpp"
#include "WindowManager.hpp"
#include "framework/UserText.hpp"
#include "mcp/EndpointLimits.hpp"
#include "mcp/LogNames.hpp"
#include "sketch/SketchController.hpp"
#include "view/SpaceMouseController.hpp"

namespace mitcad {
namespace {

constexpr double kPi = 3.14159265358979323846;
// ui_pick's points in one call.
constexpr int kMaxPickPoints = 64;

[[noreturn]] void refuse(const QString& reason) {
  qInfo().noquote() << QStringLiteral("MCP refused: %1")
                           .arg(logname::text(mcp::echoed(agentText(reason), mcp::kRefusalLogChars)));
  throw std::runtime_error(reason.toStdString());
}

QJsonArray xyz(const gp_XYZ& v) { return QJsonArray{v.X(), v.Y(), v.Z()}; }

QJsonValue boxJson(const Bnd_Box& box) {
  if (box.IsVoid()) {
    return QJsonValue();
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return QJsonObject{{QStringLiteral("min"), QJsonArray{x0, y0, z0}},
                     {QStringLiteral("max"), QJsonArray{x1, y1, z1}},
                     {QStringLiteral("size"), QJsonArray{x1 - x0, y1 - y0, z1 - z0}},
                     {QStringLiteral("center"), QJsonArray{(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0}}};
}

QJsonObject hitJson(const OcctViewer::ViewHit& hit) {
  return {{QStringLiteral("point"), xyz(hit.point.XYZ())},
          {QStringLiteral("normal"), xyz(hit.normal.XYZ())},
          {QStringLiteral("uid"), QString::fromStdString(hit.uid)},
          {QStringLiteral("occurrence"), QString::fromStdString(hit.occurrence)},
          {QStringLiteral("bbox"), boxJson(hit.bounds)},
          {QStringLiteral("distance"), hit.distance}};
}

// A camera as a move's reply gives it: compact, the pose and projection.
QJsonObject compactCamera(const CameraState& camera) {
  return {{QStringLiteral("eye"), xyz(camera.eye.XYZ())},
          {QStringLiteral("target"), xyz(camera.target.XYZ())},
          {QStringLiteral("up"), xyz(camera.up.XYZ())},
          {QStringLiteral("height"), camera.height},
          {QStringLiteral("projection"),
           camera.perspective ? QStringLiteral("perspective") : QStringLiteral("orthographic")}};
}

gp_XYZ pointOf(const QString& key, const QJsonValue& given) {
  const QJsonArray array = given.toArray();
  if (array.size() != 3 || !array[0].isDouble() || !array[1].isDouble() || !array[2].isDouble()) {
    refuse(QStringLiteral("%1 must be three numbers (x, y, z in mm).").arg(key));
  }
  const gp_XYZ point(array[0].toDouble(), array[1].toDouble(), array[2].toDouble());
  if (!std::isfinite(point.X()) || !std::isfinite(point.Y()) || !std::isfinite(point.Z())) {
    refuse(QStringLiteral("%1 must contain finite numbers.").arg(key));
  }
  return point;
}

// `base` with a stream's pose given (eye, target, up, height), checked as
// a single ui_camera set checks them; `fov` gives a perspective camera's
// height from its distance when only the eye or the target moves.
CameraState posed(CameraState base, const QJsonObject& arguments, double fov) {
  const bool hasEye = arguments.contains(QStringLiteral("eye"));
  const bool hasTarget = arguments.contains(QStringLiteral("target"));
  const bool hasHeight = arguments.contains(QStringLiteral("height"));
  if (hasEye) {
    base.eye = gp_Pnt(pointOf(QStringLiteral("eye"), arguments.value(QStringLiteral("eye"))));
  }
  if (hasTarget) {
    base.target = gp_Pnt(pointOf(QStringLiteral("target"), arguments.value(QStringLiteral("target"))));
  }
  const double distance = base.eye.Distance(base.target);
  if (!std::isfinite(distance) || distance <= Precision::Confusion()) {
    refuse(QStringLiteral("The eye and the target must be apart."));
  }
  const gp_XYZ direction = base.target.XYZ() - base.eye.XYZ();
  if (arguments.contains(QStringLiteral("up"))) {
    const gp_XYZ up = pointOf(QStringLiteral("up"), arguments.value(QStringLiteral("up")));
    if (!std::isfinite(up.Modulus()) || up.Modulus() <= Precision::Confusion() ||
        !std::isfinite(up.Crossed(direction).Modulus()) ||
        up.Crossed(direction).Modulus() <= 1e-9 * up.Modulus() * direction.Modulus()) {
      refuse(QStringLiteral("up must be a vector across the view direction."));
    }
    base.up = gp_Dir(up);
  } else if (gp_Vec(base.up).Crossed(gp_Vec(direction)).Magnitude() <= 1e-9 * distance) {
    // Looking along the current up: another up across the new direction.
    const gp_Dir along(direction);
    base.up = std::abs(along.Z()) < 0.9 ? gp_Dir(0, 0, 1) : gp_Dir(0, 1, 0);
  }
  if (hasHeight) {
    const double height = arguments.value(QStringLiteral("height")).toDouble();
    if (!std::isfinite(height) || !(height > 0.0)) {
      refuse(QStringLiteral("height must be more than 0 mm."));
    }
    base.height = height;
  } else if ((base.perspective || base.orthographicFaces) && (hasEye || hasTarget)) {
    // The eye given stays where it is: the height follows from its distance.
    base.height = 2.0 * distance * std::tan(fov * kPi / 360.0);
  }
  if (!std::isfinite(base.height) || !(base.height > 0.0)) {
    refuse(QStringLiteral("The resulting camera height must be finite and more than 0 mm."));
  }
  return base;
}

} // namespace

QJsonObject MainWindow::mcpViewportJson() const {
  const int viewWidth = m_viewer->width();
  const int viewHeight = m_viewer->height();
  const std::optional<QPointF> cursor = mcpViewCursor();
  // This design's window is the active one: the application's active
  // window, and the design the window manager made active in it.
  const bool focused = isActiveWindow() && m_viewer->isVisible() &&
                       (windowManager() == nullptr || windowManager()->activeWindow() == this);
  return {{QStringLiteral("aspect"), viewHeight > 0 ? double(viewWidth) / double(viewHeight) : 1.0},
          {QStringLiteral("view_size"), QJsonArray{viewWidth, viewHeight}},
          {QStringLiteral("cursor"), cursor ? QJsonValue(QJsonArray{cursor->x(), cursor->y()}) : QJsonValue()},
          {QStringLiteral("focused"), focused}};
}

std::optional<QPointF> MainWindow::mcpViewCursor() const {
  const int viewWidth = m_viewer->width();
  const int viewHeight = m_viewer->height();
  if (!m_viewer->isVisible() || viewWidth <= 0 || viewHeight <= 0) {
    return std::nullopt;
  }
  const QPoint global = QCursor::pos();
  // Over another window (a dialog, another application's) the pointer is
  // not in this view, wherever that window lies.
  if (const QWidget* top = QApplication::topLevelAt(global); top != nullptr && top != m_viewer->window()) {
    return std::nullopt;
  }
  const QPointF local = m_viewer->mapFromGlobal(QPointF(global));
  if (local.x() < 0.0 || local.y() < 0.0 || local.x() >= viewWidth || local.y() >= viewHeight) {
    return std::nullopt;
  }
  return QPointF(2.0 * local.x() / viewWidth - 1.0, 1.0 - 2.0 * local.y() / viewHeight);
}

QJsonObject MainWindow::mcpCameraMotion(const QJsonObject& arguments, const QString& motion) {
  if (motion != QStringLiteral("move") && motion != QStringLiteral("end")) {
    refuse(QStringLiteral("motion must be move or end."));
  }
  static const QStringList kTaken{QStringLiteral("document"), QStringLiteral("motion"), QStringLiteral("eye"),
                                  QStringLiteral("target"), QStringLiteral("up"), QStringLiteral("height")};
  bool hasPose = false;
  for (const QString& key : arguments.keys()) {
    if (!kTaken.contains(key)) {
      refuse(QStringLiteral("With motion, ui_camera takes only eye, target, up and height; give %1 in a call "
                            "without motion.")
                 .arg(key));
    }
    hasPose = hasPose || (key != QStringLiteral("document") && key != QStringLiteral("motion"));
  }
  if (motion == QStringLiteral("move")) {
    if (!hasPose) {
      refuse(QStringLiteral("A move takes eye, target, up or height."));
    }
    const CameraState pose = posed(m_viewer->cameraMotionBase(), arguments, m_viewer->fieldOfView());
    const OcctViewer::CameraMotionCounts counts = m_viewer->moveCameraMotion(pose, m_mcpCaller);
    // Compact: the pose waits for the next frame; the camera is the one the
    // view has now (the last pose a frame applied).
    return {{QStringLiteral("motion"), QStringLiteral("move")},
            {QStringLiteral("pose"), static_cast<qint64>(counts.pose)},
            {QStringLiteral("applied_pose"), static_cast<qint64>(counts.applied)},
            {QStringLiteral("coalesced"), static_cast<qint64>(counts.coalesced)},
            {QStringLiteral("revision"), static_cast<qint64>(m_viewer->cameraRevision())},
            {QStringLiteral("camera"), compactCamera(m_viewer->camera())}};
  }
  // The end: a final pose, if given, at once; then the view settles.
  std::optional<CameraState> pose;
  if (hasPose) {
    pose = posed(m_viewer->cameraMotionBase(), arguments, m_viewer->fieldOfView());
  }
  const bool streamed = m_viewer->cameraMotionActive();
  m_viewer->noteCameraCause(OcctViewer::CameraCause::Mcp, m_mcpCaller);
  const OcctViewer::CameraMotionCounts counts =
      m_viewer->endCameraMotion(pose, QStringLiteral("ended by its client"));
  m_viewer->settleCamera();
  return {{QStringLiteral("motion"), QStringLiteral("end")},
          {QStringLiteral("streamed"), streamed},
          {QStringLiteral("pose"), static_cast<qint64>(counts.pose)},
          {QStringLiteral("applied_pose"), static_cast<qint64>(counts.applied)},
          {QStringLiteral("submitted"), static_cast<qint64>(counts.submitted)},
          {QStringLiteral("drawn"), static_cast<qint64>(counts.drawn)},
          {QStringLiteral("coalesced"), static_cast<qint64>(counts.coalesced)},
          {QStringLiteral("frames"), static_cast<qint64>(counts.frames)},
          {QStringLiteral("changed"), streamed || pose.has_value()},
          {QStringLiteral("revision"), static_cast<qint64>(m_viewer->cameraRevision())},
          {QStringLiteral("camera"), mcpCameraJson()},
          {QStringLiteral("viewport"), mcpViewportJson()}};
}

QJsonObject MainWindow::mcpPick(const QJsonObject& arguments) {
  const QJsonArray at = arguments.contains(QStringLiteral("at")) ? arguments.value(QStringLiteral("at")).toArray()
                                                                 : QJsonArray{QStringLiteral("cursor")};
  if (at.isEmpty() || at.size() > kMaxPickPoints) {
    refuse(QStringLiteral("at lists 1 to %1 points.").arg(kMaxPickPoints));
  }
  const bool first = arguments.value(QStringLiteral("first")).toBool(true);
  const bool selectionOnly = arguments.value(QStringLiteral("selection")).toBool(false);
  // Only the selected bodies (a body selected, or one of its faces, edges
  // or vertices): the others neither hit nor hide.
  std::set<std::pair<std::string, std::string>> chosen;
  std::function<bool(const std::string&, const std::string&)> accept;
  if (selectionOnly) {
    for (const SelectionItem& item : m_selection) {
      if (item.kind == SelectKind::Body || item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
          item.kind == SelectKind::Vertex) {
        chosen.emplace(item.owner.toStdString(), item.occurrence.toStdString());
      }
    }
    accept = [&chosen](const std::string& uid, const std::string& occurrence) {
      return chosen.count({uid, occurrence}) > 0;
    };
  }
  const QString wrong = QStringLiteral("Each point of at is \"cursor\", \"center\" or [x, y] with x and y from -1 to 1 "
                                       "(the view's middle 0, 0; its lower left -1, -1).");
  QJsonArray points;
  QJsonArray picks;
  for (const QJsonValue& value : at) {
    std::optional<QPointF> point;
    if (value.isString()) {
      if (value.toString() == QStringLiteral("cursor")) {
        point = mcpViewCursor();
      } else if (value.toString() == QStringLiteral("center")) {
        point = QPointF(0.0, 0.0);
      } else {
        refuse(wrong);
      }
    } else {
      const QJsonArray pair = value.toArray();
      if (pair.size() != 2 || !pair[0].isDouble() || !pair[1].isDouble()) {
        refuse(wrong);
      }
      const double x = pair[0].toDouble();
      const double y = pair[1].toDouble();
      if (!std::isfinite(x) || !std::isfinite(y) || std::abs(x) > 1.0 || std::abs(y) > 1.0) {
        refuse(wrong);
      }
      point = QPointF(x, y);
    }
    if (!point) {
      // The pointer outside the view: no point, no hit.
      points.append(QJsonValue());
      picks.append(QJsonValue());
      continue;
    }
    points.append(QJsonArray{point->x(), point->y()});
    const std::vector<OcctViewer::ViewHit> hits = m_viewer->pickAt(point->x(), point->y(), first, accept);
    if (hits.empty()) {
      picks.append(QJsonValue());
    } else if (first) {
      picks.append(hitJson(hits.front()));
    } else {
      QJsonArray ordered;
      for (const OcctViewer::ViewHit& hit : hits) {
        ordered.append(hitJson(hit));
      }
      picks.append(ordered);
    }
  }
  return {{QStringLiteral("document"), m_mcpDocumentId},
          {QStringLiteral("at"), points},
          {QStringLiteral("picks"), picks},
          {QStringLiteral("first"), first},
          {QStringLiteral("selection"), selectionOnly}};
}

QJsonObject MainWindow::mcpBounds(const QJsonObject& arguments) {
  const QString of = arguments.value(QStringLiteral("of")).toString(QStringLiteral("shown"));
  Bnd_Box box;
  int count = 0;
  if (of == QStringLiteral("shown")) {
    box = m_viewer->shownBounds(&count);
  } else if (of == QStringLiteral("selection")) {
    // The selected entities' shapes are the model's, read while it is idle.
    mcpRefuseBusy();
    const Selection selection = m_selection; // those reads may wait (mitcad#7748)
    for (const SelectionItem& item : selection) {
      TopoDS_Shape shape;
      try {
        shape = itemShape(item);
      } catch (const std::exception&) {
        shape.Nullify();
      }
      if (shape.IsNull()) {
        continue;
      }
      Bnd_Box placed;
      BRepBndLib::AddOptimal(shape, placed, true, false);
      if (!placed.IsVoid()) {
        box.Add(placed);
        ++count;
      }
    }
  } else {
    refuse(QStringLiteral("of must be shown or selection."));
  }
  return {{QStringLiteral("document"), m_mcpDocumentId},
          {QStringLiteral("of"), of},
          {QStringLiteral("bounds"), boxJson(box)},
          {QStringLiteral("count"), count}};
}

void MainWindow::mcpAddNavigationState(QJsonObject& state) const {
  // Lock Rotation in force (mitcad#1910): in a sketch as it started (locked
  // unless Lock rotation in sketches is off, mitcad#4963) and toggled for
  // that sketch, elsewhere Preferences' Lock rotation. Reported only: the
  // camera calls do not keep to it.
  const bool locked = m_spaceMouse != nullptr && m_spaceMouse->rotationLocked();
  state.insert(QStringLiteral("view_locked"), locked ? QJsonValue(QStringLiteral("rotation")) : QJsonValue());
  if (!m_sketch->isActive()) {
    return;
  }
  // The 2D sketch's plane in the design's coordinates, where the view shows
  // its component.
  const geometry::Frame& frame = m_sketch->model().frame;
  QJsonObject sketch = state.value(QStringLiteral("sketch")).toObject();
  sketch.insert(QStringLiteral("plane"), QJsonObject{{QStringLiteral("origin"), xyz(frame.origin.XYZ())},
                                                     {QStringLiteral("normal"), xyz(frame.normal().XYZ())},
                                                     {QStringLiteral("x_axis"), xyz(frame.x_axis.XYZ())},
                                                     {QStringLiteral("y_axis"), xyz(frame.y_axis.XYZ())}});
  sketch.insert(QStringLiteral("rotation_locked"), locked);
  state.insert(QStringLiteral("sketch"), sketch);
}

QJsonObject MainWindow::mcpCameraResource() const {
  QJsonObject resource{{QStringLiteral("document"), m_mcpDocumentId},
                       {QStringLiteral("revision"), static_cast<qint64>(m_viewer->cameraRevision())},
                       {QStringLiteral("cause"), OcctViewer::cameraCauseName(m_viewer->cameraCause())},
                       {QStringLiteral("motion"), m_viewer->cameraMotionActive()},
                       {QStringLiteral("camera"), mcpCameraJson()}};
  if (m_viewer->cameraCause() == OcctViewer::CameraCause::Mcp) {
    resource.insert(QStringLiteral("connection"), m_viewer->cameraCauseConnection());
  }
  return resource;
}

} // namespace mitcad
