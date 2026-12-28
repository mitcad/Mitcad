// SPDX-License-Identifier: MIT
// The view while Mount Component and Mount Setup ask for a component's mount
// face (mitcad#7326, app/COMMANDS.md "Mount Component: the flow of a new
// component"): the component alone is shown, the camera glides to its
// largest flat face at 45 degrees (view/PickFaceView.hpp) and, once the face
// is picked or the panel ends, back to where it was. What is asked for is
// the command's to say (commands/BuildMountCommand.cpp, followMountPicks).
#include "../MainWindow.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <optional>
#include <utility>

#include <QPoint>
#include <QPointF>
#include <QSizeF>
#include <QString>
#include <QTimer>
#include <QtLogging>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../browser/BrowserController.hpp"
#include "../framework/Selection.hpp"
#include "../view/PickFaceView.hpp"
#include "BuildModel.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

// How much of the free part of the view the component's box fills, in the
// direction with the least room.
constexpr double kMountShare = 0.6;

} // namespace

void MainWindow::isolateForMount(const QString& component, const QString& path) {
  if (m_controller == nullptr || path.isEmpty() || (m_mountIsolated && m_mountIsolatedPath == path)) {
    return;
  }
  if (!m_mountIsolated) {
    m_mountIsolationBefore = m_isolation;
  }
  SelectionItem item;
  item.kind = SelectKind::Component;
  item.owner = component;
  item.occurrence = path;
  // Noted first: the change asks the panel for what it shows again.
  m_mountIsolatedPath = path;
  m_mountIsolated = m_controller->isolateItems(Selection{item});
}

void MainWindow::showForMount(const QString& occurrence, const std::function<TopoDS_Shape()>& bodies) {
  if (occurrence.isEmpty() || occurrence == m_mountShown || m_viewer == nullptr) {
    return;
  }
  // Noted first: the isolation below shows the panel's inputs again.
  m_mountShown = occurrence;
  // Where it goes back to: the camera before the first component asked for,
  // also when another one follows it, or where it was gliding to.
  const bool first = !m_mountViewBefore.has_value();
  if (first) {
    m_mountViewBefore = m_viewer->pendingCamera();
  }
  const CameraState& before = *m_mountViewBefore;
  m_mountPickView.reset();
  m_mountPickBox = Bnd_Box();
  try {
    const TopoDS_Shape shape = bodies ? bodies() : TopoDS_Shape();
    if (!shape.IsNull()) {
      // Seen from the original place, so that the nearest of equal views is
      // the nearest to that.
      m_mountPickView = pickFaceView(shape, gp_Dir(gp_Vec(before.target, before.eye)), before.up);
      BRepBndLib::Add(shape, m_mountPickBox);
    }
  } catch (const Standard_Failure& error) {
    qWarning().noquote() << QStringLiteral("Mount Component: no view for the mount face: %1")
                                .arg(logname::text(QString::fromUtf8(error.what())));
    m_mountPickView.reset();
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Mount Component: no view for the mount face: %1")
                                .arg(logname::text(QString::fromUtf8(error.what())));
    m_mountPickView.reset();
  }
  const bool shown = m_mountPickView && m_viewer->showForPick(m_mountPickView->toCamera, m_mountPickView->up,
                                                              m_mountPickBox, kMountShare);
  if (!shown) {
    m_mountPickView.reset();
    if (first) {
      m_mountViewBefore.reset(); // nothing moved, nothing to go back from
    }
  }
  qInfo().noquote() << (shown ? QStringLiteral("Mount Component: the view goes to %1 for its mount face").arg(occurrence)
                              : QStringLiteral("Mount Component: the view stays for the mount face of %1").arg(occurrence));
  if (shown) {
    m_mountViewToLog = true;
    connect(m_viewer, &OcctViewer::pickSettled, this, &MainWindow::logMountView, Qt::UniqueConnection);
  }
  if (!m_mountIsolated || m_mountIsolatedPath != occurrence) {
    isolateForMount(build::componentAt(occurrence, *this), occurrence);
    // After the panel has asked for the face, whose prompt would replace
    // the hint in the message band (as insertLibraryCopyForMount).
    QTimer::singleShot(0, this, [this, occurrence] {
      if (m_mountShown == occurrence) {
        showMountIsolationHint(occurrence);
      }
    });
  }
}

void MainWindow::endMountView() {
  if (m_mountShown.isEmpty()) {
    return;
  }
  m_mountShown.clear();
  m_mountPickView.reset();
  m_mountViewToLog = false;
  const std::optional<CameraState> before = std::exchange(m_mountViewBefore, std::nullopt);
  if (before && m_viewer != nullptr) {
    m_viewer->returnFromPick(*before);
    qInfo().noquote() << QStringLiteral("Mount Component: the view goes back to where it was");
  }
}

void MainWindow::logMountView() {
  if (!m_mountViewToLog || !m_mountPickView || m_viewer == nullptr) {
    return;
  }
  m_mountViewToLog = false;
  // From the camera as it is, not from what was asked for.
  const CameraState camera = m_viewer->camera();
  const gp_Dir toCamera(gp_Vec(camera.target, camera.eye));
  constexpr double kDegrees = 180.0 / 3.14159265358979323846;
  const std::optional<gp_Dir>& to = m_mountPickView->normal ? m_mountPickView->normal : m_mountPickView->axis;
  const double angle = to ? toCamera.Angle(*to) * kDegrees : 0.0;
  const double share = boxShare(*m_viewer->viewCamera(), m_mountPickBox, QSizeF(m_viewer->width(), m_viewer->height()),
                                m_viewer->uncoveredArea());
  QString line = QStringLiteral("Mount Component: the view for the mount face: %1 degrees to its %2, %3 % of the free "
                                "view filled, %4 hole(s) on it, %5 % of it seen")
                     .arg(angle, 0, 'f', 1)
                     .arg(m_mountPickView->normal ? QStringLiteral("face") : QStringLiteral("axis"))
                     .arg(share * 100.0, 0, 'f', 1)
                     .arg(m_mountPickView->holes)
                     .arg(m_mountPickView->seen * 100.0, 0, 'f', 0);
  if (m_mountPickView->point) {
    // Where a click takes the face, in the window's coordinates.
    const QPoint at = m_viewer->mapTo(window(), m_viewer->toWidgetF(*m_mountPickView->point).toPoint());
    line += QStringLiteral(", the face at %1,%2").arg(at.x()).arg(at.y());
  }
  qInfo().noquote() << line;
}

} // namespace mitcad
