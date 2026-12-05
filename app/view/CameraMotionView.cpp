// SPDX-License-Identifier: MIT
// Live MCP's scene-aware navigation in the 3D view (mitcad#3224, GitHub
// mitcad/Mitcad#934; docs/mcp.md "Scene-aware navigation"): ui_camera's
// stream of poses (`motion: "move"` and `"end"`), applied at most one per
// drawn frame, the latest one winning (view/LatestPose.hpp), with the view
// moving as during a 3D mouse motion (view/SpaceMouseView.cpp) until the
// stream ends; and what moved the camera, which the camera resource names.
#include "../OcctViewer.hpp"

#include <QDebug>
#include <QString>

#include <Graphic3d_Camera.hxx>

#include "FaceProjection.hpp"

namespace mitcad {

QString OcctViewer::cameraCauseName(CameraCause cause) {
  switch (cause) {
  case CameraCause::Mouse:
    return QStringLiteral("mouse");
  case CameraCause::Projection:
    return QStringLiteral("projection");
  case CameraCause::Resize:
    return QStringLiteral("resize");
  case CameraCause::Mcp:
    return QStringLiteral("mcp");
  case CameraCause::Command:
    break;
  }
  return QStringLiteral("command");
}

void OcctViewer::noteCameraCause(CameraCause cause, const QString& connection) {
  m_cameraCauseNoted = cause;
  m_cameraCauseNotedConnection = cause == CameraCause::Mcp ? connection : QString();
}

OcctViewer::CameraMotionCounts OcctViewer::cameraMotionCounts(quint64 pose) const {
  const LatestPose<CameraState>& poses = m_cameraMotion.poses;
  CameraMotionCounts counts;
  counts.pose = pose;
  counts.applied = poses.applied();
  counts.submitted = poses.submitted();
  counts.drawn = poses.appliedCount();
  counts.coalesced = poses.coalesced();
  counts.frames = m_cameraMotion.frames;
  return counts;
}

CameraState OcctViewer::cameraMotionBase() const {
  if (m_cameraMotion.active && m_cameraMotion.poses.waiting()) {
    return *m_cameraMotion.poses.waiting();
  }
  return pendingCamera();
}

OcctViewer::CameraMotionCounts OcctViewer::moveCameraMotion(const CameraState& pose, const QString& connection) {
  if (!m_cameraMotion.active) {
    m_cameraMotion = CameraMotion();
    m_cameraMotion.active = true;
    m_cameraMotion.connection = connection;
    // The stream takes over from an animated move and from View ›
    // Turntable, as a 3D mouse does (mitcad#3249).
    stopTurntable(QStringLiteral("an MCP camera stream"));
    AbortViewAnimation();
    // Outside a 2D sketch, Perspective with Orthographic Faces moves in
    // perspective, the height at the target kept, until the stream ends.
    if (m_orthographicFaces && !m_anaglyph && !m_editingSketch2d) {
      mitcad::setProjectionKeepingHeight(*m_view->Camera(), false);
      m_view->Invalidate();
    }
    qDebug().noquote() << QStringLiteral("MCP camera motion began");
    m_cameraStatePending = true; // the camera resource's motion (mitcad#3224)
  } else if (connection != m_cameraMotion.connection) {
    // The latest pose wins, whoever sent it: the stream is this
    // connection's now.
    m_cameraMotion.connection = connection;
  }
  const quint64 number = m_cameraMotion.poses.submit(pose);
  requestFrame();
  return cameraMotionCounts(number);
}

void OcctViewer::stepCameraMotion() {
  if (!m_cameraMotion.active) {
    return;
  }
  ++m_cameraMotion.frames;
  if (const std::optional<CameraState> pose = m_cameraMotion.poses.take()) {
    noteCameraCause(CameraCause::Mcp, m_cameraMotion.connection);
    applyMotionPose(*pose);
    // Input without a release, as a 3D mouse's: a navigation until the
    // camera keeps still (ViewNavigation's quiet time).
    navigationStep();
  }
}

void OcctViewer::applyMotionPose(const CameraState& pose) {
  // At once, without an animation; the projection is the view's own (the
  // pose keeps it, and while the stream runs followFaces keeps it
  // perspective).
  placeCamera(pose, false);
}

OcctViewer::CameraMotionCounts OcctViewer::endCameraMotion(const std::optional<CameraState>& pose, const QString& why) {
  if (!m_cameraMotion.active) {
    if (pose) {
      placeCamera(*pose, false);
    }
    return CameraMotionCounts();
  }
  const QString connection = m_cameraMotion.connection;
  quint64 number = 0;
  if (pose) {
    number = m_cameraMotion.poses.submit(*pose);
  }
  // The final pose now, not at the next frame.
  if (const std::optional<CameraState> last = m_cameraMotion.poses.take()) {
    noteCameraCause(CameraCause::Mcp, connection);
    applyMotionPose(*last);
  }
  const CameraMotionCounts counts = cameraMotionCounts(number);
  m_cameraMotion.active = false;
  // For UI tests and support (app/COMMANDS.md, "Logs that UI tests read").
  qDebug().noquote() << QStringLiteral("MCP camera motion ended (%1): %2 pose(s), %3 drawn in %4 frame(s), "
                                       "%5 replaced before a frame")
                            .arg(why)
                            .arg(counts.submitted)
                            .arg(counts.drawn)
                            .arg(counts.frames)
                            .arg(counts.coalesced);
  // At rest, as a 3D mouse motion ends: Perspective with Orthographic
  // Faces gives the camera its projection again (mitcad#2473), and the
  // layout grid is laid for the view as it is now.
  noteCameraCause(CameraCause::Mcp, connection);
  followFacesInView();
  updateGrid(true);
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
  m_cameraMotion.connection.clear();
  // The camera resource says the stream ended, at the next frame, also
  // when its last pose was drawn already and the camera keeps still.
  m_cameraStatePending = true;
  return counts;
}

void OcctViewer::endCameraMotionOf(const QString& connection, const QString& why) {
  if (m_cameraMotion.active && m_cameraMotion.connection == connection) {
    endCameraMotion(std::nullopt, why);
  }
}

} // namespace mitcad
