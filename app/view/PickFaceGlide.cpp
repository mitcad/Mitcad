// SPDX-License-Identifier: MIT
// The view's glide to a component whose face is picked, and back
// (mitcad#7326: Mount Component's Mount Face; app/COMMANDS.md "Mount
// Component: the flow of a new component"). Which way it looks is
// view/PickFaceView.hpp's; here the camera moves as every camera command
// moves it (moveCamera: OCCT's animation, or at once with Smooth view
// transitions off).
#include "../OcctViewer.hpp"

#include <algorithm>
#include <cmath>

#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QTimer>

#include <AIS_AnimationCamera.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <V3d_View.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/TestSync.hpp"
#include "PickFaceView.hpp"

namespace mitcad {
namespace {

// A framing follows the panels that open or grow with it, and a view resized
// with it, until the view has rested and this long (ms) has passed. Not a time
// from its beginning: the Browser's rows of a component brought in are laid
// out over several turns of the event loop, and a large design keeps that
// busy for longer than the glide takes. Later the camera is the user's.
constexpr int kPickSettles = 250;

} // namespace

bool OcctViewer::glidesForPick() const {
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  return !m_pickGlideEnd.IsNull() && !animation.IsNull() && !animation->IsStopped() &&
         animation->CameraEnd() == m_pickGlideEnd;
}

bool OcctViewer::framePick(const PickFraming& framing) {
  bool framed = false;
  const bool ran = runViewOperation(QStringLiteral("view for a pick"), [this, &framing, &framed] {
    m_viewStep = "the pick's camera";
    const occ::handle<Graphic3d_Camera> end = new Graphic3d_Camera();
    end->Copy(m_view->Camera());
    // The view's size now: a frame gives it to the camera only later.
    end->SetAspect(static_cast<double>(width()) / height());
    end->SetDirectionFromEye(framing.toCamera.Reversed());
    end->SetUp(framing.up);
    end->OrthogonalizeUp();
    followFaces(*end); // the projection it ends in, before it is framed (mitcad#2473)
    framed = frameBoxIn(*end, framing.box, QSizeF(width(), height()), freeArea(), framing.share);
    if (!framed) {
      return;
    }
    // A fit still waiting for its frame would move the camera again; where
    // it was going is what returnFromPick's caller kept (pendingCamera).
    m_fitPending = false;
    m_framingNewDesign = false;
    m_viewStep = "the camera's move";
    m_pickGlideEnd = end;
    moveCamera(end);
  });
  return ran && framed;
}

bool OcctViewer::showForPick(const gp_Dir& toCamera, const gp_Dir& up, const Bnd_Box& box, double share) {
  m_pickFraming.reset();
  if (box.IsVoid() || width() <= 0 || height() <= 0 || m_view.IsNull()) {
    return false;
  }
  const PickFraming framing{toCamera, up, box, share};
  if (!framePick(framing)) {
    return false;
  }
  m_pickFraming = framing;
  if (m_pickSettleTimer == nullptr) {
    m_pickSettleTimer = new QTimer(this);
    m_pickSettleTimer->setSingleShot(true);
    connect(m_pickSettleTimer, &QTimer::timeout, this, &OcctViewer::settlePickFraming);
    TestSync::watch(m_pickSettleTimer); // UI tests wait for pickSettled's log
  }
  m_pickSettleClock.start();
  m_pickSettleTimer->start(kPickSettles);
  return true;
}

void OcctViewer::settlePickFraming() {
  // Fired late, the event loop was held up: what changed meanwhile is not
  // laid out yet, so it has another turn.
  const bool late = m_pickSettleClock.elapsed() > 2 * kPickSettles;
  if (late || glidesForPick() || isNavigating()) {
    m_pickSettleClock.start();
    m_pickSettleTimer->start(kPickSettles);
    return;
  }
  m_pickFraming.reset();
  emit pickSettled();
}

void OcctViewer::followPickFraming() {
  if (!m_pickFraming) {
    return;
  }
  // Another camera move took over: the user's navigation stops the glide
  // where it is, a camera command goes elsewhere.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const double within = 1e-6 * std::max(1.0, camera->Distance());
  const bool there = !m_pickGlideEnd.IsNull() && ViewAnimation()->IsStopped() &&
                     camera->Eye().Distance(m_pickGlideEnd->Eye()) <= within &&
                     camera->Center().Distance(m_pickGlideEnd->Center()) <= within;
  if (!(there || glidesForPick())) {
    m_pickFraming.reset();
    return;
  }
  const PickFraming framing = *m_pickFraming;
  framePick(framing);
}

void OcctViewer::returnFromPick(const CameraState& camera) {
  m_pickFraming.reset();
  if (m_pickSettleTimer != nullptr) {
    m_pickSettleTimer->stop();
  }
  m_pickGlideEnd.Nullify();
  setCamera(camera);
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!animation.IsNull() && !animation->IsStopped()) {
    m_pickGlideEnd = animation->CameraEnd();
  }
}

} // namespace mitcad
