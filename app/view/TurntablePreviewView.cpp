// SPDX-License-Identifier: MIT
// Export Turntable's Preview in the 3D view (mitcad#5433; app/COMMANDS.md
// "Export Turntable: Quality and Preview"): the export's own frame cameras
// (view/TurntableExport.cpp, its job in preview mode) put on the view one
// after another at the frame rate, then the camera it began with back.
// Only the camera changes here: the job poses the bodies of an exploded
// view or a motion study as the export does and shows the design as it
// was at the end. The check that nothing else moved the view is
// turntableCameraMoved (view/Turntable.hpp).
#include "../OcctViewer.hpp"

#include <cmath>

#include <QString>
#include <QTimer>

#include <Graphic3d_Camera.hxx>

#include "Turntable.hpp"

namespace mitcad {

void OcctViewer::beginTurntablePreview() {
  // The view's own turn would move the camera against the frames.
  stopTurntable(QStringLiteral("a turntable preview started"));
  // From where a glide or a pending fit is going, as the export starts.
  settleCamera();
  m_turntablePreviewLast = new Graphic3d_Camera(m_view->Camera());
  // A navigation while it plays: the rendered view waits for its end.
  m_navigationState.setTurning(true);
  updateNavigation();
}

gp_Dir OcctViewer::showTurntablePreviewCamera(const occ::handle<Graphic3d_Camera>& camera) {
  const occ::handle<Graphic3d_Camera>& view = m_view->Camera();
  const double aspect = view->Aspect();
  // A frame of another aspect (Follow the parts frames the parts in the
  // chosen size): the height it shows, in the view's aspect (OCCT's scale
  // is the height in a view wider than tall, else its width).
  const double height = camera->ViewDimensions().Y();
  view->Copy(camera);
  if (std::abs(camera->Aspect() - aspect) > 1e-12 && height > 0.0 && aspect > 0.0) {
    view->SetAspect(aspect);
    view->SetScale(aspect >= 1.0 ? height : height * aspect);
  }
  if (m_turntablePreviewLast.IsNull()) {
    m_turntablePreviewLast = new Graphic3d_Camera(view);
  } else {
    m_turntablePreviewLast->Copy(view);
  }
  m_view->Invalidate();
  requestFrame();
  return view->Direction();
}

bool OcctViewer::turntablePreviewMoved() const {
  return !m_turntablePreviewLast.IsNull() && turntableCameraMoved(*m_turntablePreviewLast, *m_view->Camera());
}

void OcctViewer::endTurntablePreview(const occ::handle<Graphic3d_Camera>& start) {
  m_turntablePreviewLast.Nullify();
  if (!start.IsNull()) {
    m_view->Camera()->Copy(start);
    m_view->Invalidate();
  }
  m_navigationState.setTurning(false);
  // The camera rests from here (logCamera, and the projection Perspective
  // with Orthographic Faces gives it at rest), as after View › Turntable.
  m_restTimer->start();
  updateNavigation();
  requestFrame();
}

} // namespace mitcad
