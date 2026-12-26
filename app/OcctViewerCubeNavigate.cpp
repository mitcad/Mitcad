// SPDX-License-Identifier: MIT
// The orientation cube's Pan and Zoom controls (mitcad#3794, GitHub
// mitcad/Mitcad#1307): two glass capsules in the cube's corner, one above
// the other below the left arrow, with MitCad's hand and magnifier. A press
// on one with the left button starts the view's own drag at the middle of
// the part of the view the cards leave free (freeArea): the pointer's
// motion from the press moves that drag, so Pan moves the view both ways
// and Zoom zooms in as the pointer goes up and out as it goes down, about
// that middle (OcctViewer::UpdateZoom). The drag is the pointer move
// gesture's (OcctViewer::cubeNavigateButton), whatever the mouse mapping
// binds, by Preferences' pan and zoom speeds, and each step that moves the
// camera is the user's navigation (viewNavigated). It ends at the left
// button's release, wherever the pointer is then (the control keeps the
// mouse), at a release the control never got (the next move without the
// button), and at any cut-off of the view's input
// (cancelPointerInteraction: the window deactivated, a dialog). A press
// without a move is a click: the camera stays as it was. The controls take
// their input themselves: no selection, no sketch tool, no cube orbit and
// no move of the corner starts from them (OcctViewerCubePlace.cpp leaves
// them out of Space's move). They lie inside the corner's square, so the
// corner's footprint (its hit test, its clamping in the free area, the
// cards' clearance and Compact view's nest) already holds them, at every
// cube size, Floating and Docked.
#include "OcctViewer.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <limits>
#include <utility>
#include <vector>

#include <QMouseEvent>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>
#include <QtLogging>

#include "framework/Diagnostics.hpp"
#include "view/Navigation.hpp"
#include "view/NavigationPreferences.hpp"
#include "view/ViewCube.hpp"

namespace mitcad {

namespace {

// A press that moves no further than this (pixels, along both axes
// together) is a click, which leaves the camera where it is.
constexpr int kCubeNavigateClick = 4;
// At the cube's size 100 %: each control 22 x 22 with a 14 pixel icon, their
// middles 71 left of the cube's middle and 48 and 74 below it: under the
// left arrow (its middle at -68,0), left of the down arrow (0,68), clear of
// the cube itself in any view and inside the corner's square (90 left of
// the middle, 90 below it).
constexpr int kControlSize = 22;
constexpr int kControlIcon = 14;
constexpr int kControlLeft = -71;
constexpr int kPanDown = 48;
constexpr int kZoomDown = 74;

QString controlName(NavigationAction action) {
  return action == NavigationAction::Zoom ? QStringLiteral("Zoom") : QStringLiteral("Pan");
}

// How far apart two rectangles are (below 0: they overlap), as
// logCubeCorner measures the corner's buttons.
int apart(const QRect& a, const QRect& b) {
  const int apartX = std::max(a.left(), b.left()) - std::min(a.right(), b.right()) - 1;
  const int apartY = std::max(a.top(), b.top()) - std::min(a.bottom(), b.bottom()) - 1;
  return std::max(apartX, apartY);
}

// A control: the Home button's glass, its own press, moves and release
// (never a click of the tool button), none of them passed on to the view.
class CubeNavigateButton : public ViewCubeHomeButton {
public:
  using Press = std::function<void(const QPointF&)>;
  using Motion = std::function<void(const QPointF&, Qt::MouseButtons)>;

  CubeNavigateButton(QWidget* parent, Press press, Motion move, Motion release)
      : ViewCubeHomeButton(parent), m_press(std::move(press)), m_move(std::move(move)),
        m_release(std::move(release)) {}

protected:
  void mousePressEvent(QMouseEvent* event) override { take(event); }
  // A second click soon after the first is a press as well.
  void mouseDoubleClickEvent(QMouseEvent* event) override { take(event); }

  void mouseMoveEvent(QMouseEvent* event) override {
    ViewCubeHomeButton::mouseMoveEvent(event); // the hover's tint
    event->accept();                           // not the view's hover beneath
    m_move(event->globalPosition(), event->buttons());
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    event->accept();
    if (event->button() == Qt::LeftButton) {
      setDown(false);
    }
    m_release(event->globalPosition(), event->buttons());
  }

private:
  void take(QMouseEvent* event) {
    event->accept(); // another button's press too: nothing, and not the view's
    if (event->button() != Qt::LeftButton) {
      return;
    }
    setDown(true);
    m_press(event->globalPosition());
  }

  Press m_press;
  Motion m_move;
  Motion m_release;
};

} // namespace

void OcctViewer::setupCubeNavigate() {
  const auto make = [this](NavigationAction action, const QString& name) {
    auto* control = new CubeNavigateButton(
        this, [this, action](const QPointF& global) { cubeNavigatePress(action, global); },
        [this](const QPointF& global, Qt::MouseButtons buttons) { cubeNavigateMove(global, buttons); },
        [this](const QPointF& global, Qt::MouseButtons buttons) { cubeNavigateRelease(global, buttons); });
    control->setObjectName(name);
    control->setAutoRaise(true);
    // Dragged only: the keyboard pans and zooms with the view's own keys.
    control->setFocusPolicy(Qt::NoFocus);
    // The navigation's own words (Preferences' Navigation page).
    control->setAccessibleName(navigationActionText(action));
    return control;
  };
  m_cubePan = make(NavigationAction::Pan, QStringLiteral("orientationCubePan"));
  m_cubePan->setCursor(Qt::SizeAllCursor);
  m_cubePan->setToolTip(tr("%1: drag to move the view").arg(navigationActionText(NavigationAction::Pan)));
  m_cubeZoom = make(NavigationAction::Zoom, QStringLiteral("orientationCubeZoom"));
  m_cubeZoom->setCursor(Qt::SizeVerCursor);
  m_cubeZoom->setToolTip(
      tr("%1: drag up to zoom in, down to zoom out").arg(navigationActionText(NavigationAction::Zoom)));
  m_cubePan->setAccessibleDescription(m_cubePan->toolTip());
  m_cubeZoom->setAccessibleDescription(m_cubeZoom->toolTip());
  // Where a drag left the camera once it rests (for UI tests and reports).
  connect(this, &OcctViewer::cameraRested, this, [this] {
    if (!m_cubeNavigateEnded || m_cubeNavigate) {
      return;
    }
    const CubeNavigate ended = *m_cubeNavigateEnded;
    m_cubeNavigateEnded.reset();
    const CameraState now = camera();
    qDebug().noquote() << QStringLiteral("Orientation cube %1 control moved the view: target %2 mm away, "
                                         "height %3 to %4 mm")
                              .arg(controlName(ended.action))
                              .arg(ended.camera.target.Distance(now.target), 0, 'f', 3)
                              .arg(ended.camera.height, 0, 'f', 3)
                              .arg(now.height, 0, 'f', 3);
  });
}

bool OcctViewer::isCubeNavigateControl(const QObject* widget) const {
  return widget != nullptr && (widget == m_cubePan || widget == m_cubeZoom);
}

void OcctViewer::sizeCubeNavigate() {
  if (m_cubePan == nullptr || m_cubeZoom == nullptr) {
    return;
  }
  const QSize size(cubeScaledSize(kControlSize), cubeScaledSize(kControlSize));
  const QSize icon(cubeScaledSize(kControlIcon), cubeScaledSize(kControlIcon));
  for (ViewCubeHomeButton* control : {m_cubePan, m_cubeZoom}) {
    control->setIconSize(icon);
    control->setFixedSize(size);
  }
}

void OcctViewer::placeCubeNavigate() {
  if (m_cubePan == nullptr || m_cubeZoom == nullptr) {
    return;
  }
  // From the cube's middle, at the cube's size, wherever the corner is.
  const QPoint middle = cubeMiddle();
  const auto place = [this, &middle](QWidget* control, int down) {
    const QPoint at = middle + QPoint(cubeScaled(kControlLeft), cubeScaled(down));
    control->move(at - QPoint(control->width() / 2, control->height() / 2));
    control->setVisible(!m_nativeControls && m_cubeShown); // hidden with the cube (mitcad#5428)
    control->raise();
  };
  place(m_cubePan, kPanDown);
  place(m_cubeZoom, kZoomDown);
  if (m_cubeMove || !uiPlacesLogged()) {
    return; // logged where the corner is dropped
  }
  // For UI tests: "Orientation cube navigation controls 100 %: 22x22 icon
  // 14; clear by 24 px, inside the corner" (how far the nearest of the Home
  // button, the arrows, where they show in a face view, and the handle is
  // from either control, and whether both lie in the corner's square), then
  // "Orientation cube Pan control at x,y" and "... Zoom control at x,y"
  // (their middles in the window).
  std::vector<QRect> others{m_homeButton->geometry()};
  for (const auto& [id, arrow] : m_cubeArrows) {
    (void)id;
    others.push_back(arrow->geometry());
  }
  if (m_cubeHandle != nullptr) {
    others.push_back(m_cubeHandle->geometry());
  }
  int clear = std::numeric_limits<int>::max();
  for (const QRect& other : others) {
    clear = std::min({clear, apart(m_cubePan->geometry(), other), apart(m_cubeZoom->geometry(), other)});
  }
  const QRect square = cubeSquare();
  const bool inside = square.contains(m_cubePan->geometry()) && square.contains(m_cubeZoom->geometry());
  const QPoint pan = mapTo(window(), m_cubePan->geometry().center());
  const QPoint zoom = mapTo(window(), m_cubeZoom->geometry().center());
  const QString measures = QStringLiteral("Orientation cube navigation controls %1 %: %2x%3 icon %4; clear by %5 px, %6")
                               .arg(m_cubeScale)
                               .arg(m_cubePan->width())
                               .arg(m_cubePan->height())
                               .arg(m_cubePan->iconSize().width())
                               .arg(clear)
                               .arg(inside ? QStringLiteral("inside the corner") : QStringLiteral("outside the corner"));
  const QString panAt = QStringLiteral("Orientation cube Pan control at %1,%2").arg(pan.x()).arg(pan.y());
  const QString zoomAt = QStringLiteral("Orientation cube Zoom control at %1,%2").arg(zoom.x()).arg(zoom.y());
  const QString lines = measures + QLatin1Char('\n') + panAt + QLatin1Char('\n') + zoomAt;
  if (lines != m_loggedCubeNavigate) {
    m_loggedCubeNavigate = lines;
    qDebug().noquote() << measures;
    qDebug().noquote() << panAt;
    qDebug().noquote() << zoomAt;
  }
}

void OcctViewer::cubeNavigatePress(NavigationAction action, const QPointF& global) {
  if (m_cubeNavigate) {
    endCubeNavigate(false); // a press after a release the control never got
  }
  // A view without its graphics (mitcad#2125) has no camera to move.
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    qDebug().noquote() << QStringLiteral("Orientation cube %1 control: no graphics, the press is ignored")
                              .arg(controlName(action));
    return;
  }
  // The view's other drags end here; one the view still counts as held lost
  // its release to another widget (the control's press could not have
  // landed otherwise), and is cut off as the view's hover cuts it off.
  endPointerMove();
  endScrollDrag();
  if (PressedMouseButtons() != Aspect_VKeyMouse_NONE || m_navigationState.buttons() || m_cubePress || m_dragItem) {
    cancelPointerInteraction();
  }
  const QPointF start = freeArea().center() * devicePixelRatioF();
  CubeNavigate drag;
  drag.action = action;
  drag.pressAt = global;
  drag.start = start;
  drag.point = start;
  drag.camera = camera();
  m_cubeNavigate = drag;
  m_cubeNavigateEnded.reset();
  // A navigation until the button goes up, as a drag on the view is.
  m_navigationState.setButtons(true);
  updateNavigation();
  cubeNavigateButton(action, start, true);
  qDebug().noquote() << QStringLiteral("Orientation cube %1 control pressed").arg(controlName(action));
  requestFrame();
}

void OcctViewer::cubeNavigateMove(const QPointF& global, Qt::MouseButtons buttons) {
  if (!m_cubeNavigate) {
    return;
  }
  if (!buttons.testFlag(Qt::LeftButton)) {
    endCubeNavigate(false); // a release the control never got
    return;
  }
  CubeNavigate& drag = *m_cubeNavigate;
  const QPointF offset = global - drag.pressAt;
  if (!drag.moved && std::abs(offset.x()) + std::abs(offset.y()) <= kCubeNavigateClick) {
    return; // a click so far
  }
  if (!drag.moved) {
    drag.moved = true;
    closePickList(QStringLiteral("view moved")); // its items move (mitcad#1703)
  }
  const QPointF point = drag.start + offset * devicePixelRatioF();
  if (point == drag.point) {
    return;
  }
  drag.point = point;
  if (cubeNavigateStep(drag.action, point)) {
    cameraMoved();
    requestFrame();
  }
}

void OcctViewer::cubeNavigateRelease(const QPointF& global, Qt::MouseButtons buttons) {
  if (!m_cubeNavigate || buttons.testFlag(Qt::LeftButton)) {
    return; // another button's release: the drag goes on
  }
  cubeNavigateMove(global, Qt::LeftButton); // where it was let go
  endCubeNavigate(false);
}

void OcctViewer::endCubeNavigate(bool cancel) {
  if (!m_cubeNavigate) {
    return;
  }
  const CubeNavigate drag = *m_cubeNavigate;
  m_cubeNavigate.reset();
  for (ViewCubeHomeButton* control : {m_cubePan, m_cubeZoom}) {
    if (control != nullptr) {
      control->setDown(false);
    }
  }
  // The synthetic button up where the drag got to: no click of the view
  // (its keys select nothing), and the navigation ends with the next frame.
  cubeNavigateButton(drag.action, drag.point, false);
  buttonsReleased();
  const QString name = controlName(drag.action);
  if (cancel) {
    qDebug().noquote() << QStringLiteral("Orientation cube %1 control: drag cancelled").arg(name);
  } else if (!drag.moved) {
    qDebug().noquote() << QStringLiteral("Orientation cube %1 control: click, the view stays").arg(name);
  } else {
    qDebug().noquote() << QStringLiteral("Orientation cube %1 control released").arg(name);
  }
  if (drag.moved) {
    m_cubeNavigateEnded = drag;
    // Its rest is logged (cameraRested) once the view keeps still after
    // the release, also when the last step was drawn before it.
    m_restedView.clear();
    cameraMoved();
  }
  requestFrame();
}

} // namespace mitcad
