// SPDX-License-Identifier: MIT
// The 3D view's side of a 3D mouse (mitcad#951): OcctViewer's camera moved
// at each frame by SpaceMouseController's rates (moveSpaceMouseCamera,
// SpaceMouseCamera.hpp, through the pure spaceMouseMove) in the 3D mouse's
// Navigation mode and with its Lock horizon (mitcad#978), each frame's
// step paced and the motion's timing logged by SpaceMouseTiming.hpp
// (mitcad#1023). The wheel is ignored during a motion and shortly after it
// (SpaceMouseWheelGuard.hpp, mitcad#1981).
#include "../OcctViewer.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>

#include <QDebug>

#include <Graphic3d_Camera.hxx>
#include <Standard_Failure.hxx>
#include <gp_Pnt.hxx>

#include "FaceProjection.hpp"
#include "SpaceMouseCamera.hpp"

namespace mitcad {

void OcctViewer::setSpaceMouseRates(const SpaceMouseRates& rates) {
  // A hidden view (another workspace in front of it) keeps still.
  const SpaceMouseRates next = isVisible() ? rates : SpaceMouseRates();
  const bool wasMoving = m_spaceMouse.moving();
  m_spaceMouse = next;
  if (!next.moving()) {
    if (wasMoving) {
      endSpaceMouse();
    }
    return;
  }
  if (!wasMoving) {
    stopTurntable(QStringLiteral("the 3D mouse")); // the user navigates (mitcad#3249)
    m_spaceMouseClock.invalidate();
    m_spaceMousePivot.reset();
    m_spaceMousePacer.reset();
    m_spaceMouseTiming = SpaceMouseTiming();
    m_spaceMouseGridRebuilds = m_gridRebuilds;
    m_spaceMouseTurned = 0.0;
    m_spaceMousePanned = 0.0;
    m_spaceMouseStartScale = 0.0;
  }
  requestFrame();
}

void OcctViewer::spaceMouseInput(bool deflected) {
  m_spaceMouseWheel.motion(spaceMouseNow(), deflected);
}

std::int64_t OcctViewer::spaceMouseNow() {
  if (!m_spaceMouseWheelClock.isValid()) {
    m_spaceMouseWheelClock.start();
  }
  return static_cast<std::int64_t>(m_spaceMouseWheelClock.elapsed());
}

void OcctViewer::endSpaceMouse() {
  m_spaceMouseClock.invalidate();
  m_spaceMousePivot.reset();
  if (m_spaceMouseTiming.frames > 0) {
    // The last frame's grid rebuild (it comes after the frame's step).
    m_spaceMouseTiming.gridRebuilds += m_gridRebuilds - m_spaceMouseGridRebuilds;
    // For UI tests and support (app/COMMANDS.md, "Logs that UI tests read"):
    // the frames' timing (mitcad#1023: an uneven motion shows as a low
    // rate or a long frame, and whether a grid rebuild fell in it); the
    // zoom is the camera's own, its scale before over its scale now.
    const double scale = m_view->Camera()->Scale();
    const double zoom = scale > 0.0 && m_spaceMouseStartScale > 0.0 ? m_spaceMouseStartScale / scale : 1.0;
    // The mode and the horizon lock it moved in (mitcad#978).
    const SpaceMouseSettings& settings = m_navigation.spaceMouse;
    qDebug().noquote() << QStringLiteral("3D mouse motion: %1 frame(s), %2, turned %3 degrees, panned %4 view "
                                         "heights, zoom %5x, %6 mode%7")
                              .arg(m_spaceMouseTiming.frames)
                              .arg(m_spaceMouseTiming.text())
                              .arg(m_spaceMouseTurned, 0, 'f', 1)
                              .arg(m_spaceMousePanned, 0, 'f', 2)
                              .arg(zoom, 0, 'f', 2)
                              .arg(QLatin1String(spaceMouseModeId(settings.mode)),
                                   settings.lockHorizon ? QStringLiteral(", horizon locked") : QString());
  }
  m_spaceMouseTiming = SpaceMouseTiming();
  // At rest, Perspective with Orthographic Faces gives the camera its
  // projection again (mitcad#2473): orthographic where it looks along a
  // face.
  if (m_orthographicFaces) {
    // ui_navigate's motion settles as its connection's (mitcad#3226).
    if (m_spaceMouseConnection) {
      noteCameraCause(CameraCause::Mcp, *m_spaceMouseConnection);
    }
    followFacesInView();
    requestFrame();
  }
}

void OcctViewer::stepSpaceMouse() {
  if (!m_spaceMouse.moving()) {
    return;
  }
  // The time since the motion's last frame (none for its first), and the
  // step it moves the camera by: the mean of the last frames' times, so
  // that frames begun at uneven times move the view by even amounts, and
  // a stall is not made up (SpaceMouseTiming.hpp, mitcad#1023).
  double interval = -1.0;
  if (m_spaceMouseClock.isValid()) {
    interval = std::max(static_cast<double>(m_spaceMouseClock.nsecsElapsed()) / 1.0e9, 0.0);
  }
  m_spaceMouseClock.start();
  const double seconds = m_spaceMousePacer.step(interval);
  // A grid rebuild in the previous frame fell in this interval.
  const int rebuilt = m_spaceMouseTiming.frames > 0 ? m_gridRebuilds - m_spaceMouseGridRebuilds : 0;
  m_spaceMouseGridRebuilds = m_gridRebuilds;
  m_spaceMouseTiming.gridRebuilds += rebuilt;
  try {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    if (m_spaceMouseTiming.frames == 0) {
      AbortViewAnimation(); // the device takes over from an animated move
      // Outside a 2D sketch the hybrid mode uses perspective during 3D
      // mouse motion. Apply it before the first step, preserving height.
      if (m_orthographicFaces && !m_anaglyph && !m_editingSketch2d) {
        mitcad::setProjectionKeepingHeight(*camera, false);
      }
      m_spaceMouseStartScale = camera->Scale();
    }
    SpaceMouseStyle style;
    style.mode = m_navigation.spaceMouse.mode;
    style.lockHorizon = m_navigation.spaceMouse.lockHorizon; // not the mouse's Constrained orbit (mitcad#978)
    const bool aboutEye = style.mode == SpaceMouseMode::Fly && !camera->IsOrthographic();
    if (m_spaceMouse.turning() && !m_spaceMousePivot && !aboutEye) {
      // The orbit's centre, taken as the motion begins, as a mouse orbit
      // takes it when its drag begins (Fly turns about the eye instead);
      // OCCT's own, the middle of what is shown: the mouse's fixed or
      // cursor center (mitcad#1791) is not the 3D mouse's.
      m_spaceMousePivot = AIS_ViewController::GravityPoint(m_context, m_view);
    }
    moveSpaceMouseCamera(*camera, m_spaceMousePivot.value_or(camera->Center()), m_spaceMouse, seconds, style);
  } catch (const Standard_Failure& failure) {
    qWarning().noquote() << QStringLiteral("3D mouse motion failed: %1").arg(QString::fromUtf8(failure.what()));
    m_spaceMouse = SpaceMouseRates();
    endSpaceMouse();
    return;
  }
  const SpaceMouseRates& rates = m_spaceMouse;
  const double turn = m_navigation.spaceMouse.lockHorizon ? std::hypot(rates.pitch, rates.yaw)
                                                    : std::sqrt(rates.pitch * rates.pitch + rates.yaw * rates.yaw +
                                                                rates.roll * rates.roll);
  m_spaceMouseTiming.frame(interval, rebuilt > 0);
  m_spaceMouseTurned += turn * seconds * 180.0 / 3.14159265358979323846;
  m_spaceMousePanned += std::hypot(rates.panX, rates.panY) * seconds;
  m_view->Invalidate();
  cameraMoved();
  // The user's, for live MCP's camera resource (mitcad#3224), or the MCP
  // connection's whose ui_navigate gives the rates (mitcad#3226).
  if (m_spaceMouseConnection) {
    noteCameraCause(CameraCause::Mcp, *m_spaceMouseConnection);
  } else {
    noteCameraCause(CameraCause::Mouse);
  }
  // Input without a release: a navigation until the camera keeps still
  // (ViewNavigation's quiet time, docs/rendering.md).
  navigationStep();
  requestFrame(); // the next frame goes on with the motion
}

} // namespace mitcad
