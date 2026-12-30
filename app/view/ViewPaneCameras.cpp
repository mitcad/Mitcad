// SPDX-License-Identifier: MIT
// The 3D view's part of Multiple Viewports (mitcad#7663, view/ViewPanes.hpp):
// its camera taken and put back as it moves from pane to pane, a pane's first
// camera, and the picture of a pane the view is not over.
#include <cmath>
#include <utility>

#include <QImage>
#include <QScopeGuard>
#include <QSize>
#include <QSizeF>

#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Diagnostics.hpp"
#include "CameraHeight.hpp"
#include "FaceProjection.hpp"
#include "PaneCamera.hpp"
#include "StereoProjection.hpp"

namespace mitcad {

PaneCamera OcctViewer::takePaneCamera() {
  stopTurntable(QStringLiteral("another viewport")); // it turns one view (mitcad#3249)
  closePickList(QStringLiteral("another viewport")); // its rows are this camera's
  if (m_pointerInputPending && isVisible() && !headlessUiTest()) {
    // A click is picked as the next frame is drawn: by the camera it was
    // made with.
    grabFramebuffer();
  }
  settleCamera(); // a glide or a pending fit made now
  // The hover's highlight goes with the pointer.
  m_context->ClearDetected(false);
  PaneCamera taken;
  taken.camera = new Graphic3d_Camera(m_view->Camera());
  taken.orthographicFaces = m_orthographicFaces;
  taken.monoPerspective = m_monoPerspective;
  return taken;
}

void OcctViewer::showPaneCamera(const PaneCamera& pane) {
  if (pane.camera.IsNull()) {
    return;
  }
  m_orthographicFaces = pane.orthographicFaces;
  // Anaglyph 3D turned on since: it goes back to the pane's own projection.
  m_monoPerspective =
      m_anaglyph && !pane.camera->IsStereo() ? !pane.camera->IsOrthographic() : pane.monoPerspective;
  Graphic3d_Camera& camera = *m_view->Camera();
  if (width() > 0 && height() > 0) {
    camera.SetAspect(static_cast<double>(width()) / height());
  }
  mitcad::copyCameraKeepingAspect(camera, pane.camera);
  keepProjection(camera);
  // The pointer may be at the same pixel as in the pane before.
  ResetPreviousMoveTo();
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

PaneCamera OcctViewer::paneCameraAlong(const gp_Dir& direction, const gp_Dir& up, bool perspective) {
  PaneCamera made;
  made.camera = new Graphic3d_Camera(m_view->Camera());
  made.monoPerspective = perspective;
  runViewOperation(QStringLiteral("viewport camera"), [this, &made, &direction, &up, perspective] {
    Graphic3d_Camera& camera = *made.camera;
    mitcad::setMonoKeepingHeight(camera, !perspective, m_perspectiveFieldOfView);
    if (camera.IsOrthographic() == perspective) {
      mitcad::setProjectionKeepingHeight(camera, !perspective);
    }
    camera.SetEyeAndCenter(camera.Center().Translated(gp_Vec(direction) * -camera.Distance()), camera.Center());
    camera.SetUp(up);
    camera.OrthogonalizeUp();
    if (width() > 0 && height() > 0) {
      camera.SetAspect(static_cast<double>(width()) / height());
    }
    // The pane's projection is its own, whatever the view's mode gives.
    const bool faces = std::exchange(m_orthographicFaces, false);
    const auto restore = qScopeGuard([this, faces] { m_orthographicFaces = faces; });
    fitCamera(made.camera);
  });
  return made;
}

QImage OcctViewer::panePicture(const PaneCamera& pane, const QSize& size) {
  const qreal ratio = devicePixelRatioF();
  QImage picture = snapshotFrom(pane.camera, (QSizeF(size) * ratio).toSize());
  if (!picture.isNull()) {
    picture.setDevicePixelRatio(ratio);
  }
  return picture;
}

} // namespace mitcad
