// SPDX-License-Identifier: MIT
// The orientation cube's place in the 3D view and its move (mitcad#3347,
// GitHub mitcad/Mitcad#1117; view/CubePlace.hpp): the corner (the cube with
// its Home button and its turn arrows) is dragged by its handle, or with
// Space held over it, anywhere in the view; it snaps to the free area's
// edges and corners, and the place where it is dropped is saved for the
// application. Each layout pass resolves the saved place against the free
// area and the cards over the view. From the keyboard (mitcad#3453): Tab
// from the view reaches the Home button and then the handle, which shows
// while it has the keyboard; its arrow keys move the corner a step of the
// snap distance, Delete or Backspace puts it back. The corner's Pan and Zoom
// controls (mitcad#3794, OcctViewerCubeNavigate.cpp) move with it and are
// never a Space move's start. Split from OcctViewer.cpp, whose
// placements (placeHomeButton, placeCubeArrows, applyCubePlacement) use
// the shared cubeMiddle().
#include "OcctViewer.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <utility>
#include <vector>

#include <QApplication>
#include <QCursor>
#include <QEvent>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QPainter>
#include <QPaintEvent>
#include <QPen>
#include <QStringList>
#include <QTimer>
#include <QToolButton>
#include <QWidget>
#include <QtLogging>

#include "framework/Diagnostics.hpp"
#include "framework/Theme.hpp"
#include "view/ViewCube.hpp"

namespace mitcad {

namespace {

// A press on the handle that moves no further than this (pixels) is a
// click, which leaves the corner where it is.
constexpr int kCubeMoveClick = 4;
// How near an edge of the free area the dragged square snaps flush with it
// (pixels at the cube's size 100 %).
constexpr int kCubeSnapReach = 16;
// The handle's middle from the cube's middle at 100 %: at the corner's lower
// right, where no arrow is (they are at the sides, below and at the upper
// right).
constexpr int kHandleRight = 60;

// Widget pixels per unit of the cube's own coordinates (device pixels at
// the cube's size: sizeViewCube gave it baseSize at ratio 1 and 100 %,
// times the device pixel ratio and the cube's size in percent).
double cubeWidgetScale(const AIS_ViewCube& cube, double baseSize, int percent) {
  const double size = viewCubeSize(cube);
  return size > 0.0 ? baseSize * percent / 100.0 / size : 1.0;
}
constexpr int kHandleDown = 62;

// The snapped edges of the free area while the corner is dragged: thin
// lines in the Handle role over the view, which take no input.
class CubeSnapLines : public QWidget {
public:
  explicit CubeSnapLines(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("orientationCubeSnapLines"));
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setAttribute(Qt::WA_NoSystemBackground);
    setFocusPolicy(Qt::NoFocus);
    hide();
  }

  void showLines(const QRect& room, Qt::Edges edges, const QColor& color) {
    if (edges == Qt::Edges() || parentWidget() == nullptr) {
      hide();
      return;
    }
    m_room = room;
    m_edges = edges;
    m_color = color;
    setGeometry(parentWidget()->rect());
    show();
    raise();
    update();
  }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(QPen(m_color, 1.5));
    const QRectF room = QRectF(m_room).adjusted(0.75, 0.75, -0.75, -0.75);
    if (m_edges.testFlag(Qt::LeftEdge)) {
      painter.drawLine(room.topLeft(), room.bottomLeft());
    }
    if (m_edges.testFlag(Qt::RightEdge)) {
      painter.drawLine(room.topRight(), room.bottomRight());
    }
    if (m_edges.testFlag(Qt::TopEdge)) {
      painter.drawLine(room.topLeft(), room.topRight());
    }
    if (m_edges.testFlag(Qt::BottomEdge)) {
      painter.drawLine(room.bottomLeft(), room.bottomRight());
    }
  }

private:
  QRect m_room;
  Qt::Edges m_edges;
  QColor m_color;
};

} // namespace

void OcctViewer::setupCubeMove() {
  // A small capsule of the cube's glass, as the Home button, with the grip's
  // six dots (OcctViewer.cpp sets its icon); hidden until the pointer is
  // over the corner.
  m_cubeHandle = new ViewCubeHomeButton(this);
  m_cubeHandle->setObjectName(QStringLiteral("orientationCubeHandle"));
  m_cubeHandle->setAutoRaise(true);
  // Tab after the Home button (the constructor sets the order); shown while
  // it has the keyboard, the arrow keys move the corner, Delete and
  // Backspace put it back (mitcad#3453). A click leaves the keyboard where
  // it is.
  m_cubeHandle->setFocusPolicy(Qt::TabFocus);
  m_cubeHandle->setCursor(Qt::OpenHandCursor);
  m_cubeHandle->setToolTip(
      //: %1 a key's name: "… and Del resets it".
      tr("Drag to move the orientation cube; when focused, the arrow keys move it and %1 resets it")
          .arg(QKeySequence(Qt::Key_Delete).toString(QKeySequence::NativeText)));
  m_cubeHandle->setAccessibleName(tr("Move the orientation cube"));
  m_cubeHandle->hide();
  m_cubeSnapLines = new CubeSnapLines(this);
  // Every view follows a place saved in any window, Reset Cube Position,
  // Restore Defaults and a settings import.
  connect(&CubePlaceNotifier::instance(), &CubePlaceNotifier::cubePlaceChanged, this,
          [this] { setCubePlace(savedCubePlace()); });
}

QWidget* OcctViewer::cubeHandle() const { return m_cubeHandle; }

QWidget* OcctViewer::homeButton() const { return m_homeButton; }

QRect OcctViewer::defaultCubeSquare() const {
  const int area = cubeAreaSize();
  return {width() - m_cubeInsets.right() - area, m_cubeInsets.top(), area, area};
}

QRect OcctViewer::cubeRoom() const { return m_cubeRoom.isNull() ? rect() : m_cubeRoom; }

CubePlacement OcctViewer::resolvedCubePlacement() const {
  CubePlacement placement;
  placement.square = defaultCubeSquare();
  if (m_cubePlace.isDefault()) {
    return placement; // the layouts' own corner, as before
  }
  std::vector<CubeCard> cards = m_cubeCards;
  if (!m_badgeArea.isEmpty()) {
    cards.push_back({QStringLiteral("sketch badge"), m_badgeArea});
  }
  return resolveCubePlace(m_cubePlace, cubeRoom(), cards, cubeAreaSize(), placement.square);
}

QRect OcctViewer::cubeSquare() const { return m_cubeMove ? m_cubeMove->square : resolvedCubePlacement().square; }

QPoint OcctViewer::cubeMiddle() const {
  // cubeOffset in from the square's upper right corner, as at the view's
  // upper right before mitcad#3347.
  return cubeSquare().topLeft() + QPoint(cubeAreaSize() - cubeOffset(), cubeOffset());
}

int OcctViewer::cubeCornerDepth() const {
  if (!m_cubeShown || m_orientationCube.IsNull()) {
    return 0;
  }
  const double reach = viewCubeAxesReach(*m_orientationCube) *
                       cubeWidgetScale(*m_orientationCube, m_cubeBaseSize, m_cubeScale);
  return std::max(cubeAreaSize(), cubeOffset() + static_cast<int>(std::ceil(reach)));
}

std::vector<std::pair<QString, QRectF>> OcctViewer::cubeAxisLetterBoxes() const {
  std::vector<std::pair<QString, QRectF>> boxes;
  if (!m_cubeShown || m_orientationCube.IsNull() || m_view.IsNull()) {
    return boxes;
  }
  // The cube turns with the camera (its transform persistence keeps the
  // camera's rotation): a point of its coordinates lies along the camera's
  // right and up from its middle.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const gp_XYZ up = camera->OrthogonalizedUp().XYZ();
  const gp_XYZ right = camera->Direction().XYZ().Crossed(up);
  const double scale = cubeWidgetScale(*m_orientationCube, m_cubeBaseSize, m_cubeScale);
  const double height = viewCubeAxisLetterHeight(*m_orientationCube) * scale;
  const QPointF middle(cubeMiddle());
  const std::array<gp_XYZ, 3> letters = viewCubeAxisLetters(*m_orientationCube);
  const std::array<QString, 3> names{QStringLiteral("X"), QStringLiteral("Y"), QStringLiteral("Z")};
  for (std::size_t i = 0; i < letters.size(); ++i) {
    const QPointF at = middle + QPointF(letters[i].Dot(right), -letters[i].Dot(up)) * scale;
    boxes.emplace_back(names[i], QRectF(at.x(), at.y() - height, height, height));
  }
  return boxes;
}

void OcctViewer::logCubeAxes() {
  const std::vector<std::pair<QString, QRectF>> boxes = cubeAxisLetterBoxes();
  if (boxes.empty()) {
    m_loggedCubeAxes.clear(); // logged again once shown
    return;
  }
  QStringList under;
  for (const auto& [name, box] : boxes) {
    const QRectF letter = box;
    if (std::any_of(m_covered.begin(), m_covered.end(),
                    [&letter](const QRect& card) { return QRectF(card).intersects(letter); })) {
      under << name;
    }
  }
  const QString line = under.isEmpty()
                           ? QStringLiteral("Orientation cube axes clear of the cards")
                           : QStringLiteral("Orientation cube axes under a card: %1").arg(under.join(QStringLiteral(", ")));
  if (line != m_loggedCubeAxes) {
    m_loggedCubeAxes = line;
    qDebug().noquote() << line;
  }
}

CubeAnchor OcctViewer::cubePersistenceAnchor() const {
  if (m_cubeMove) {
    return cubePlaceOf(m_cubeMove->square, cubeRoom()).anchor;
  }
  if (m_cubePlace.isDefault() || resolvedCubePlacement().noRoom) {
    return CubeAnchor::TopRight;
  }
  return m_cubePlace.anchor;
}

QRect OcctViewer::movedCubeArea() const {
  if (!m_cubeShown || (m_cubePlace.isDefault() && !m_cubeMove)) {
    return {};
  }
  return cubeSquare();
}

void OcctViewer::setCubePlace(const CubePlace& place) {
  if (place == m_cubePlace) {
    return;
  }
  m_cubePlace = place;
  cubeCornerMoved();
  // The Floating layout: the upper right cards start below the cube and
  // Compact view nests it only at the default place.
  emit cubeAreaChanged();
}

void OcctViewer::setCubeRoom(const QRect& room, std::vector<CubeCard> cards) {
  const bool same = room == m_cubeRoom && cards.size() == m_cubeCards.size() &&
                    std::equal(cards.begin(), cards.end(), m_cubeCards.begin(),
                               [](const CubeCard& a, const CubeCard& b) { return a.name == b.name && a.rect == b.rect; });
  if (same) {
    return;
  }
  const QRect before = cubeSquare();
  m_cubeRoom = room;
  m_cubeCards = std::move(cards);
  if (cubeSquare() != before) {
    cubeCornerMoved();
  } else {
    logCubePlace(); // clamped or moved off another card in the same place
  }
}

void OcctViewer::setBadgeArea(const QRect& area) {
  if (area == m_badgeArea) {
    return;
  }
  const QRect before = cubeSquare();
  m_badgeArea = area;
  if (cubeSquare() != before) {
    cubeCornerMoved();
  }
  emit badgeAreaChanged();
}

std::vector<QRect> OcctViewer::cubeControlRects() const {
  std::vector<QRect> rects;
  if (!m_cubeShown) {
    return rects;
  }
  rects.push_back(cubeSquare());
  const auto shown = [&rects](const QWidget* control) {
    if (control != nullptr && !control->isHidden()) {
      rects.push_back(control->geometry());
    }
  };
  shown(m_homeButton);
  shown(m_cubePan);
  shown(m_cubeZoom);
  // The arrows where they show when the view is face on (the native ones
  // take the same spots), shown or not: what keeps clear of them does not
  // move as the view turns. The handle shows only under the pointer and
  // inside the corner.
  for (const auto& [id, arrow] : m_cubeArrows) {
    (void)id;
    if (arrow != nullptr) {
      rects.push_back(arrow->geometry());
    }
  }
  return rects;
}

void OcctViewer::cubeCornerMoved() {
  if (m_cubeMove) {
    applyCubePersistence(); // only its place while dragged
    sceneChanged();
  } else {
    applyCubePlacement();
  }
  placeHomeButton();
  placeCubeArrows(); // and the handle, and the place's line
  if (!m_cubeMove) {
    m_loggedCamera.clear(); // the cube's places moved
    m_restTimer->start();
    // The watermark, the view's hint, the rendered view's message and the
    // sketch's badge keep clear of it.
    emit overlayInsetsChanged();
  }
  requestFrame();
}

void OcctViewer::placeCubeHandle() {
  if (m_cubeHandle == nullptr) {
    return;
  }
  const QPoint at = cubeMiddle() + QPoint(cubeScaled(kHandleRight), cubeScaled(kHandleDown));
  m_cubeHandle->move(at - QPoint(m_cubeHandle->width() / 2, m_cubeHandle->height() / 2));
  const bool shown = m_cubeShown && !m_nativeControls &&
                     (m_cubeHover || m_cubeMove.has_value() || m_cubeHandle->hasFocus());
  if (shown == m_cubeHandle->isHidden()) {
    m_cubeHandle->setVisible(shown);
  }
  if (shown) {
    m_cubeHandle->raise();
  }
  // Where it shows, for UI tests (not each step of a move).
  if (!m_cubeMove && uiPlacesLogged()) {
    const QPoint inWindow = mapTo(window(), m_cubeHandle->geometry().center());
    const QString line = shown ? QStringLiteral("Orientation cube handle at %1,%2").arg(inWindow.x()).arg(inWindow.y())
                               : QStringLiteral("Orientation cube handle hidden");
    if (line != m_loggedCubeHandle) {
      m_loggedCubeHandle = line;
      qDebug().noquote() << line;
    }
  }
  logCubePlace();
}

void OcctViewer::logCubePlace() {
  if (m_cubeMove) {
    return; // logged where it is dropped
  }
  m_cubePlacement = resolvedCubePlacement(); // for every user
  if (!uiPlacesLogged()) {
    return;
  }
  const QRect square = m_cubePlacement.square;
  const QPoint at = mapTo(window(), square.topLeft());
  QString line = QStringLiteral("Orientation cube place: %1 %2,%3; shown at %4,%5 %6x%7")
                     .arg(cubeAnchorName(m_cubePlace.anchor))
                     .arg(m_cubePlace.dx)
                     .arg(m_cubePlace.dy)
                     .arg(at.x())
                     .arg(at.y())
                     .arg(square.width())
                     .arg(square.height());
  if (m_cubePlacement.noRoom) {
    line += QStringLiteral(" (no room)");
  } else {
    if (m_cubePlacement.clamped) {
      line += QStringLiteral(" (clamped)");
    }
    if (!m_cubePlacement.movedOff.isEmpty()) {
      line += QStringLiteral(" (moved off %1)").arg(m_cubePlacement.movedOff);
    }
  }
  if (line != m_loggedCubePlace) {
    m_loggedCubePlace = line;
    qDebug().noquote() << line;
  }
}

bool OcctViewer::cubeMoveEvent(QObject* watched, QEvent* event) {
  const QEvent::Type type = event->type();
  switch (type) {
  case QEvent::MouseMove:
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
  case QEvent::MouseButtonRelease:
  case QEvent::KeyPress:
  case QEvent::KeyRelease:
  case QEvent::ShortcutOverride:
  case QEvent::Leave:
  case QEvent::ApplicationDeactivate:
  case QEvent::FocusIn:
  case QEvent::FocusOut:
    break;
  default:
    return false;
  }
  if (type == QEvent::ApplicationDeactivate) {
    // The releases go to another application: the move ends where it began.
    m_spaceHeld = false;
    if (m_cubeMove) {
      endCubeMove(true);
    }
    setCubeHover(false);
    return false;
  }
  if (m_cubeHandle == nullptr || watched == nullptr || !watched->isWidgetType()) {
    return false; // the window's own copy of an input event comes first
  }
  if (!m_cubeShown) {
    return false; // a hidden corner (mitcad#5428): no hover, handle, Space move or keys
  }
  auto* widget = static_cast<QWidget*>(watched);
  const bool ours = widget == this || isAncestorOf(widget);
  switch (type) {
  case QEvent::FocusIn:
  case QEvent::FocusOut:
    // The handle shows while it has the keyboard (mitcad#3453).
    if (widget == m_cubeHandle) {
      qDebug().noquote() << (type == QEvent::FocusIn ? QStringLiteral("Orientation cube handle has the keyboard")
                                                      : QStringLiteral("Orientation cube handle left the keyboard"));
      placeCubeHandle();
    }
    return false;
  case QEvent::Leave:
    if (widget == this && !m_cubeMove) {
      setCubeHover(false);
    }
    return false;
  case QEvent::MouseMove: {
    const auto* mouse = static_cast<const QMouseEvent*>(event);
    const QPoint at = mapFromGlobal(mouse->globalPosition().toPoint());
    if (m_cubeMove) {
      dragCubeTo(at);
      return true;
    }
    // A move the view (or its child) did not take goes on to the view's
    // parents: the same move, not the pointer over another widget.
    // (QWidget::isAncestorOf counts a widget as its own ancestor.)
    if (widget != this && widget->isAncestorOf(this)) {
      return false;
    }
    // Over the corner: on the view itself or one of the corner's own buttons,
    // not on another widget placed over the view (a panel's list).
    bool cornerWidget =
        widget == this || widget == m_homeButton || widget == m_cubeHandle || isCubeNavigateControl(widget);
    for (const auto& arrow : m_cubeArrows) {
      cornerWidget = cornerWidget || widget == arrow.second;
    }
    setCubeHover(cornerWidget && isVisible() && cubeSquare().contains(at));
    return false;
  }
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick: {
    const auto* mouse = static_cast<const QMouseEvent*>(event);
    if (m_cubeMove) {
      return true; // another button during the move: the move's
    }
    // The cube's Pan and Zoom controls (mitcad#3794) take their press
    // themselves, Space held or not: it pans or zooms, never moves the corner.
    if (!ours || mouse->button() != Qt::LeftButton || m_nativeControls || isCubeNavigateControl(widget)) {
      return false;
    }
    const QPoint at = mapFromGlobal(mouse->globalPosition().toPoint());
    const bool onHandle = widget == m_cubeHandle;
    if (onHandle && type == QEvent::MouseButtonDblClick) {
      resetCubePlace(); // a double-click on the handle
      return true;
    }
    if (onHandle || (m_spaceHeld && cubeSquare().contains(at))) {
      beginCubeMove(at, onHandle);
      return true;
    }
    return false;
  }
  case QEvent::MouseButtonRelease: {
    const auto* mouse = static_cast<const QMouseEvent*>(event);
    if (!m_cubeMove) {
      return false;
    }
    if (mouse->button() == Qt::LeftButton) {
      dragCubeTo(mapFromGlobal(mouse->globalPosition().toPoint()));
      endCubeMove(false);
    }
    return true;
  }
  default:
    break;
  }
  // The keys: Escape ends a move where it began; Space held over the corner
  // while the 3D view has the keyboard moves it (no tool turns on it).
  auto* key = static_cast<QKeyEvent*>(event);
  if (key->key() == Qt::Key_Escape && m_cubeMove) {
    if (type == QEvent::ShortcutOverride) {
      event->accept();
    } else if (type == QEvent::KeyPress) {
      endCubeMove(true);
    }
    return true;
  }
  const bool plain = (key->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
  // Tab on the Home button goes on to the handle, which is hidden until the
  // pointer is over the corner (a hidden widget takes no Tab): shown first,
  // then given the keyboard (mitcad#3453). Shift+Tab from the handle goes
  // back to the Home button by the Tab order itself.
  if (widget == m_homeButton && key->key() == Qt::Key_Tab && plain && !m_nativeControls && !m_cubeMove &&
      m_homeButton->hasFocus()) {
    if (type == QEvent::ShortcutOverride) {
      event->accept(); // no shortcut of Tab while the keyboard is in the corner
    } else if (type == QEvent::KeyPress) {
      m_cubeHandle->show();
      m_cubeHandle->setFocus(Qt::TabFocusReason);
      placeCubeHandle(); // hidden again if the keyboard did not get there
    }
    return true;
  }
  // The focused handle's keys (mitcad#3453): an arrow moves the corner a
  // step of the snap distance, Delete or Backspace puts it back at the
  // default place. Taken before any shortcut of these keys (Delete would
  // delete the selection).
  if (widget == m_cubeHandle && plain && !m_cubeMove && m_cubeHandle->hasFocus()) {
    const int reach = cubeScaled(kCubeSnapReach);
    QPoint step;
    switch (key->key()) {
    case Qt::Key_Left: step = QPoint(-reach, 0); break;
    case Qt::Key_Right: step = QPoint(reach, 0); break;
    case Qt::Key_Up: step = QPoint(0, -reach); break;
    case Qt::Key_Down: step = QPoint(0, reach); break;
    default: break;
    }
    const bool reset = key->key() == Qt::Key_Delete || key->key() == Qt::Key_Backspace;
    if (!step.isNull() || reset) {
      if (type == QEvent::ShortcutOverride) {
        event->accept();
      } else if (type == QEvent::KeyPress) {
        if (reset) {
          resetCubePlace();
        } else {
          stepCubePlace(step);
        }
      }
      return true; // and their releases
    }
  }
  if (key->key() != Qt::Key_Space || !plain) {
    return false;
  }
  if (type == QEvent::KeyRelease) {
    if (!m_spaceHeld) {
      return false;
    }
    if (!key->isAutoRepeat()) {
      m_spaceHeld = false;
      qDebug().noquote() << "Orientation cube: Space released";
      updateCubeMoveCursor();
    }
    return true;
  }
  if (m_spaceHeld) {
    if (type == QEvent::ShortcutOverride) {
      event->accept();
    }
    return true; // its repeats
  }
  // Only while the 3D view itself has the keyboard: Space of any other
  // focused widget (a list's check box, a button, a text entry, a dialog
  // or a menu) stays that widget's.
  if ((!m_cubeHover && !m_cubeMove) || QApplication::focusWidget() != this || widget != this ||
      QApplication::activeModalWidget() != nullptr || QApplication::activePopupWidget() != nullptr) {
    return false;
  }
  if (type == QEvent::ShortcutOverride) {
    event->accept(); // no shortcut of Space over the corner
    return true;
  }
  m_spaceHeld = true;
  qDebug().noquote() << "Orientation cube: Space held";
  updateCubeMoveCursor();
  return true;
}

void OcctViewer::setCubeHover(bool over) {
  if (over == m_cubeHover) {
    return;
  }
  m_cubeHover = over;
  placeCubeHandle();
  updateCubeMoveCursor();
}

void OcctViewer::setCubeShown(bool shown) {
  m_cubeWanted = shown;
  updateCubeShown();
}

void OcctViewer::updateCubeShown() {
  // A small pane of Multiple Viewports has no room for it (mitcad#7663).
  const qint64 square = cubeAreaSize();
  const bool room = !m_inPanes || 4 * square * square <= static_cast<qint64>(width()) * height();
  const bool shown = m_cubeWanted && room;
  if (shown == m_cubeShown) {
    return;
  }
  if (!shown) {
    // A move or a Pan or Zoom drag of the corner ends where it began.
    if (m_cubeMove) {
      endCubeMove(true);
    }
    if (m_cubeNavigate) {
      endCubeNavigate(true);
    }
    m_spaceHeld = false;
    m_cubePress = false;
    setCubeHover(false);
  }
  m_cubeShown = shown;
  qDebug().noquote() << (shown ? QStringLiteral("Orientation cube shown") : QStringLiteral("Orientation cube hidden"));
  if (!shown) {
    // Taken out, not only erased: shown again, it is drawn anew at the
    // camera's eye, place, size and style of then.
    if (m_context->IsDisplayed(m_orientationCube)) {
      m_context->Remove(m_orientationCube, false);
    }
    if (m_homeButton->hasFocus() || m_cubeHandle->hasFocus()) {
      setFocus(Qt::OtherFocusReason); // the keyboard back to the view, not lost with the button
    }
  } else if (m_glAttached) {
    // Before the view has its window the first attach displays it.
    applyCubePlacement();
    if (!m_context->IsDisplayed(m_orientationCube)) {
      m_context->Display(m_orientationCube, 0, 0, false);
    }
    updateCubeEye();
  }
  placeHomeButton();
  updateCubeArrows();
  placeCubeArrows(); // the native arrows, the handle and the Pan and Zoom controls
  sceneChanged();
  m_loggedCamera.clear();
  m_restTimer->start();
  // The Floating layout's upper right cards and Compact view's nest, the
  // watermark, the view's hint and the sketch overlay use or leave the corner.
  emit cubeAreaChanged();
  emit overlayInsetsChanged();
  requestFrame();
}

void OcctViewer::beginCubeMove(const QPoint& at, bool handle) {
  const QRect square = cubeSquare();
  CubeMove started;
  started.pressAt = at;
  started.grab = at - square.topLeft();
  started.from = square;
  started.square = square;
  started.handle = handle;
  m_cubeMove = started;
  m_cubePress = false;
  qDebug().noquote() << QStringLiteral("Orientation cube move started by %1")
                            .arg(handle ? QStringLiteral("its handle") : QStringLiteral("Space"));
  placeCubeHandle();
  updateCubeMoveCursor();
}

void OcctViewer::dragCubeTo(const QPoint& at) {
  if (!m_cubeMove) {
    return;
  }
  if (!m_cubeMove->moved && (at - m_cubeMove->pressAt).manhattanLength() <= kCubeMoveClick) {
    return; // a click so far
  }
  m_cubeMove->moved = true;
  const QRect room = cubeRoom();
  const CubeSnap snap =
      snapCubeSquare(QRect(at - m_cubeMove->grab, m_cubeMove->from.size()), room, cubeScaled(kCubeSnapReach));
  if (snap.square == m_cubeMove->square && snap.edges == m_cubeMove->edges) {
    return;
  }
  m_cubeMove->square = snap.square;
  m_cubeMove->edges = snap.edges;
  static_cast<CubeSnapLines*>(m_cubeSnapLines)
      ->showLines(room, snap.edges, viewColor(ColorRole::Handle, m_backgroundDark));
  cubeCornerMoved();
}

void OcctViewer::endCubeMove(bool cancel) {
  if (!m_cubeMove) {
    return;
  }
  const CubeMove ended = *m_cubeMove;
  const QRect room = cubeRoom();
  m_cubeMove.reset();
  m_cubeSnapLines->hide();
  if (!cancel && ended.moved) {
    // The anchor corner nearest to the square's middle and the offset from
    // it, saved (not an undo step: it changes no design); every other view
    // follows through the notifier.
    const CubePlace place = cubePlaceOf(ended.square, room);
    qDebug().noquote() << QStringLiteral("Orientation cube moved to %1").arg(cubePlaceText(place));
    const bool changed = place != m_cubePlace;
    m_cubePlace = place;
    saveCubePlace(place);
    cubeCornerMoved();
    if (changed) {
      emit cubeAreaChanged();
    }
  } else {
    if (cancel) {
      qDebug().noquote() << "Orientation cube move cancelled";
    }
    cubeCornerMoved(); // back where it was
  }
  updateCubeMoveCursor();
}

void OcctViewer::resetCubePlace() {
  qDebug().noquote() << "Orientation cube place reset";
  saveCubePlace(CubePlace{});
}

void OcctViewer::stepCubePlace(const QPoint& step) {
  const QRect room = cubeRoom();
  const int size = cubeAreaSize();
  if (room.width() < size || room.height() < size) {
    return; // no room to move in
  }
  // From where the corner shows (clamped or moved off a card as it is); the
  // default place from its own square in the free area, which the layouts'
  // corner need not be flush with.
  const CubePlacement shown = resolvedCubePlacement();
  const QRect from = m_cubePlace.isDefault() || shown.noRoom ? cubeSquareAt(m_cubePlace, room, size) : shown.square;
  const CubePlace place = steppedCubePlace(from, room, step);
  if (place == m_cubePlace) {
    return; // at the free area's edge
  }
  // Saved as a drop is (not an undo step); every other view follows.
  qDebug().noquote() << QStringLiteral("Orientation cube moved by the keyboard to %1").arg(cubePlaceText(place));
  m_cubePlace = place;
  saveCubePlace(place);
  cubeCornerMoved();
  emit cubeAreaChanged();
}

void OcctViewer::updateCubeMoveCursor() {
  // The closed hand while moving; the open one while Space is held over the
  // corner (the handle shows its own open hand). Not while a cube drag
  // hides the pointer (mitcad#4234): its override is on top until the
  // release, which calls this again.
  if (m_cubeDragHidden) {
    return;
  }
  const int wanted = m_cubeMove ? int(Qt::ClosedHandCursor)
                     : (m_spaceHeld && m_cubeHover) ? int(Qt::OpenHandCursor)
                                                    : -1;
  if (wanted == m_cubeCursor) {
    return;
  }
  if (m_cubeCursor >= 0 && wanted >= 0) {
    QGuiApplication::changeOverrideCursor(QCursor(static_cast<Qt::CursorShape>(wanted)));
  } else if (wanted >= 0) {
    QGuiApplication::setOverrideCursor(QCursor(static_cast<Qt::CursorShape>(wanted)));
  } else {
    QGuiApplication::restoreOverrideCursor();
  }
  m_cubeCursor = wanted;
}

} // namespace mitcad
