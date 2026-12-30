// SPDX-License-Identifier: MIT
// View › Turntable in the 3D view (mitcad#3249, OcctViewer::startTurntable;
// app/COMMANDS.md "Turntable"): the camera turned at each frame the view
// draws, by the time since the frame before, about the design's Z axis
// through the middle of the shown bodies' box, by Export Turntable's
// camera (turntableCamera) from the camera it began at, so that rounding
// does not pile up over many turns. Only the camera changes: the model and
// its history are untouched, and nothing is written. The plain logic
// (the angle, the turns, the measure logged as it stops) is in
// view/LiveTurntable.hpp.
#include "../OcctViewer.hpp"

#include <algorithm>
#include <cmath>

#include <QDebug>
#include <QString>
#include <QTimer>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <Standard_Failure.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "FaceProjection.hpp"
#include "LiveTurntable.hpp"
#include "Navigation.hpp"
#include "Turntable.hpp"

namespace mitcad {
namespace {

QString turntableVector(const gp_XYZ& v, int decimals) {
  return QStringLiteral("(%1, %2, %3)")
      .arg(QString::number(v.X(), 'f', decimals), QString::number(v.Y(), 'f', decimals),
           QString::number(v.Z(), 'f', decimals));
}

// Whether `camera` is not where `last` left it: its eye, its target or its
// up moved by more than rounding noise against its distance to the target.
bool movedSince(const Graphic3d_Camera& last, const Graphic3d_Camera& camera) {
  const double span = std::max(1.0, last.Eye().Distance(last.Center()));
  const double tolerance = 1e-9 * span;
  return camera.Eye().Distance(last.Eye()) > tolerance || camera.Center().Distance(last.Center()) > tolerance ||
         camera.Up().Angle(last.Up()) > 1e-9;
}

} // namespace

bool OcctViewer::startTurntable() {
  if (m_turntable) {
    return true;
  }
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    qInfo().noquote() << QStringLiteral("View turntable not started: the view has no window yet");
    return false;
  }
  // From where a glide or a pending fit is going, not from half-way.
  settleCamera();
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  // Perspective with Orthographic Faces (mitcad#2473): in perspective
  // while the view turns, as during a 3D mouse's motion; at rest again it
  // gives the camera its projection (logCamera).
  if (m_orthographicFaces && !m_anaglyph && !m_editingSketch2d && camera->IsOrthographic()) {
    mitcad::setProjectionKeepingHeight(*camera, false);
    m_view->Invalidate();
  }
  // About the design's Z axis through the middle of the shown bodies, as
  // Export Turntable's default axis (without those Fit leaves out as absurdly
  // far away, mitcad#7100); without bodies through the view's target.
  gp_Pnt centre = camera->Center();
  const Bnd_Box box = framedBodiesBox();
  if (!box.IsVoid()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    centre = gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
  }
  LiveTurntableState turn;
  turn.axis = gp_Ax1(centre, gp::DZ());
  turn.start = new Graphic3d_Camera(camera);
  turn.last = new Graphic3d_Camera(camera);
  turn.speed = sanitizeTurntableSpeed(m_navigation.turntableSpeed);
  turn.clock.start();
  m_turntable = turn;
  // A navigation while it turns (ViewNavigation): the rendered view waits.
  m_navigationState.setTurning(true);
  updateNavigation();
  const LiveTurntableMeasure at = measureLiveTurntable(*turn.start, *turn.start, turn.axis, 0.0);
  qInfo().noquote() << QStringLiteral("View turntable on: about the design's Z axis through %1 at %2 deg/s, "
                                      "camera direction %3, tilt %4 deg, %5")
                           .arg(turntableVector(centre.XYZ(), 3), QString::number(turn.speed, 'f', 1),
                                turntableVector(turn.start->Direction().XYZ(), 4),
                                QString::number(at.tilt, 'f', 2),
                                turn.start->IsOrthographic() ? QStringLiteral("orthographic")
                                                             : QStringLiteral("perspective"));
  emit turntableChanged(true);
  requestFrame();
  return true;
}

void OcctViewer::stopTurntable(const QString& why) {
  if (!m_turntable) {
    return;
  }
  const LiveTurntableState turn = *m_turntable;
  m_turntable.reset();
  m_navigationState.setTurning(false);
  // What the turn did: measured on the camera its last step set (another
  // camera move that stopped it has already moved the view's).
  const LiveTurntableMeasure measure = measureLiveTurntable(*turn.start, *turn.last, turn.axis, turn.angle);
  const double seconds = static_cast<double>(turn.clock.nsecsElapsed()) / 1.0e9;
  qInfo().noquote() << QStringLiteral("View turntable off (%1): %2 deg in %3 s, %4 full turn(s); the camera turned "
                                      "%5 deg about the axis, %6 deg expected, off by %7 deg; tilt %8 deg (%9 at the "
                                      "start), target %10 mm from the axis (%11 at the start), zoom %12 of the start's")
                           .arg(why, QString::number(turn.angle, 'f', 1), QString::number(seconds, 'f', 2))
                           .arg(liveTurntableTurns(turn.angle))
                           .arg(QString::number(measure.turned, 'f', 2), QString::number(measure.expected, 'f', 2),
                                QString::number(measure.off, 'f', 3), QString::number(measure.tilt, 'f', 2),
                                QString::number(measure.startTilt, 'f', 2), QString::number(measure.target, 'f', 3),
                                QString::number(measure.startTarget, 'f', 3), QString::number(measure.zoom, 'f', 4));
  // The camera rests from here (logCamera: "Camera direction …", and the
  // projection Perspective with Orthographic Faces gives it at rest).
  m_restTimer->start();
  updateNavigation();
  emit turntableChanged(false);
  requestFrame();
}

void OcctViewer::stepTurntable() {
  if (!m_turntable) {
    return;
  }
  if (!isVisible() || !m_documentVisible) {
    stopTurntable(QStringLiteral("the view was hidden"));
    return;
  }
  LiveTurntableState& turn = *m_turntable;
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  // Anything else that moved the camera since the last step (a fit made
  // now, a projection or lens change, a camera put back) takes the view
  // over.
  if (movedSince(*turn.last, *camera)) {
    stopTurntable(QStringLiteral("the camera moved"));
    return;
  }
  // The time since the last frame (none for the first), the speed as the
  // settings have it now (Preferences › Navigation applies at once).
  const double now = static_cast<double>(turn.clock.nsecsElapsed()) / 1.0e9;
  const double seconds = turn.time < 0.0 ? 0.0 : now - turn.time;
  turn.time = now;
  const double speed = sanitizeTurntableSpeed(m_navigation.turntableSpeed);
  turn.angle = liveTurntableAngle(turn.angle, speed, seconds);
  try {
    // From the start camera by the angle within the turn: whole turns
    // left out, so that the angle stays small however long it turns.
    const occ::handle<Graphic3d_Camera> turned =
        turntableCamera(turn.start, turn.axis, std::fmod(turn.angle, 360.0));
    camera->SetEyeAndCenter(turned->Eye(), turned->Center());
    camera->SetUp(turned->Up());
    turn.last->Copy(camera);
  } catch (const Standard_Failure& failure) {
    stopTurntable(QStringLiteral("the turn failed: %1").arg(QString::fromUtf8(failure.what())));
    return;
  }
  m_view->Invalidate();
  const int turns = liveTurntableTurns(turn.angle);
  if (turns > turn.turns || speed != turn.speed) {
    turn.turns = turns;
    turn.speed = speed;
    qDebug().noquote() << QStringLiteral("View turntable: %1 full turn(s) at %2 deg/s")
                              .arg(turns)
                              .arg(QString::number(speed, 'f', 1));
  }
  requestFrame(); // the next frame turns on
}

} // namespace mitcad
