// SPDX-License-Identifier: MIT
#include "ViewPanes.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QFontMetrics>
#include <QLabel>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QResizeEvent>
#include <QScopeGuard>
#include <QStringList>
#include <QTimer>
#include <QWheelEvent>
#include <QtLogging>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../framework/BusyTurns.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Theme.hpp"
#include "CameraHeight.hpp"
#include "DefaultView.hpp"

namespace mitcad {
namespace {

constexpr int kFrame = 2; // the active pane's outline
constexpr int kGap = 4;   // between two panes
// The least room of a pane beside the cards; with less the panes go under
// them.
constexpr int kLeastWidth = 150;
constexpr int kLeastHeight = 120;
// The pictures of a slow scene wait for as long as they took, at most this.
constexpr qint64 kMostWaitMs = 200;
constexpr qint64 kQuickMs = 30;

// The panes' first views: along the design's axes, whatever the sketch's own
// frame, as View › Standard Views' of the same names.
struct PaneView {
  const char* key;
  int column;
  int row;
  gp_Dir direction;
  gp_Dir up;
  bool perspective;
};

const std::array<PaneView, ViewPanes::kPanes>& paneViews() {
  static const std::array<PaneView, ViewPanes::kPanes> views = {{
      {"top", 0, 0, gp_Dir(0, 0, -1), gp_Dir(0, 1, 0), false},
      {"front", 0, 1, gp_Dir(0, 1, 0), gp_Dir(0, 0, 1), false},
      {"right", 1, 1, gp_Dir(-1, 0, 0), gp_Dir(0, 0, 1), false},
      {"isometric", 1, 0, isometricViewDirection(), gp_Dir(0, 0, 1), true},
  }};
  return views;
}

QMargins insideCell(const QMargins& insets, const QRect& cell, const QSize& area) {
  return QMargins(std::max(0, insets.left() - cell.left()), std::max(0, insets.top() - cell.top()),
                  std::max(0, insets.right() - (area.width() - cell.right() - 1)),
                  std::max(0, insets.bottom() - (area.height() - cell.bottom() - 1)));
}

std::vector<QRect> insideCell(const std::vector<QRect>& rects, const QRect& cell) {
  std::vector<QRect> out;
  for (const QRect& rect : rects) {
    const QRect part = rect.intersected(cell);
    if (!part.isEmpty()) {
      out.push_back(part.translated(-cell.topLeft()));
    }
  }
  return out;
}

} // namespace

// ---------------------------------------------------------------------------
// A pane

ViewPane::ViewPane(ViewPanes& panes, int index, QWidget* parent) : QWidget(parent), m_panes(panes), m_index(index) {
  setObjectName(QStringLiteral("viewPane_") + paneKey());
  setMouseTracking(true);
  setFocusPolicy(Qt::NoFocus); // the keyboard is the view's
  setAttribute(Qt::WA_OpaquePaintEvent);
  hide();
}

QString ViewPane::paneKey() const {
  return QString::fromLatin1(paneViews()[static_cast<std::size_t>(m_index)].key);
}

bool ViewPane::paneActive() const { return m_panes.activePane() == m_index; }

QPointF ViewPane::paneToWidget(const gp_Pnt& design) const {
  if (paneActive()) {
    return m_panes.viewer().toWidgetF(design);
  }
  if (m_camera.camera.IsNull()) {
    return QPointF();
  }
  const gp_Pnt ndc = m_camera.camera->Project(design);
  return QPointF((ndc.X() + 1.0) * 0.5 * width(), (1.0 - ndc.Y()) * 0.5 * height());
}

gp_Pnt ViewPane::paneToDesign(const QPointF& at) const {
  const occ::handle<Graphic3d_Camera>& camera = paneActive() ? m_panes.viewer().viewCamera() : m_camera.camera;
  if (camera.IsNull() || width() <= 0 || height() <= 0) {
    return gp_Pnt();
  }
  const double depth = camera->Project(camera->Center()).Z();
  return camera->UnProject(gp_Pnt(2.0 * at.x() / width() - 1.0, 1.0 - 2.0 * at.y() / height(), depth));
}

QRectF ViewPane::paneUncovered() const {
  // The widest strip beside the cards, as OcctViewer::freeArea.
  QRectF free(rect());
  for (const QRect& card : insideCell(m_panes.m_covering.covered, geometry())) {
    if (card.width() > width() / 2) {
      if (card.center().y() > height() / 2) {
        free.setBottom(std::min<qreal>(free.bottom(), card.top()));
      } else {
        free.setTop(std::max<qreal>(free.top(), card.bottom() + 1));
      }
    } else if (card.center().x() < width() / 2) {
      free.setLeft(std::max<qreal>(free.left(), card.right() + 1));
    } else {
      free.setRight(std::min<qreal>(free.right(), card.left()));
    }
  }
  return free.width() < 0.3 * width() || free.height() < 0.3 * height() ? QRectF(rect()) : free;
}

bool ViewPane::event(QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseMove:
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonRelease:
  case QEvent::MouseButtonDblClick:
  case QEvent::Wheel:
    if (m_panes.paneInput(*this, event)) {
      event->accept();
      return true;
    }
    break;
  case QEvent::Leave:
    m_panes.paneLeft(*this);
    break;
  default:
    break;
  }
  return QWidget::event(event);
}

void ViewPane::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  painter.fillRect(rect(), m_panes.viewer().sketchHaloColor());
  if (!m_picture.isNull()) {
    // The picture of the size before while the window is resized.
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.drawImage(QRectF(rect()), m_picture);
  }
}

void ViewPane::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  if (m_camera.camera.IsNull() || width() <= 0 || height() <= 0) {
    return;
  }
  // The height shown stays, as in the view (mitcad#1000).
  Graphic3d_Camera& camera = *m_camera.camera;
  const double shown = camera.ViewDimensions().Y();
  camera.SetAspect(static_cast<double>(width()) / height());
  if (std::isfinite(shown) && shown > 0.0) {
    setVisibleHeight(camera, shown);
  }
}

// ---------------------------------------------------------------------------
// The area

ViewPanes::ViewPanes(OcctViewer& viewer, QWidget* parent)
    : QWidget(parent), m_viewer(viewer), m_pictureTimer(new QTimer(this)) {
  setObjectName(QStringLiteral("viewPanes"));
  setFocusPolicy(Qt::NoFocus);
  for (int i = 0; i < kPanes; ++i) {
    const auto at = static_cast<std::size_t>(i);
    m_panes[at] = new ViewPane(*this, i, this);
    m_titles[at] = new QLabel(this);
    m_titles[at]->setObjectName(QStringLiteral("viewPaneTitle_") + m_panes[at]->paneKey());
    m_titles[at]->setAlignment(Qt::AlignCenter);
    m_titles[at]->setAutoFillBackground(true);
    m_titles[at]->hide();
  }
  viewer.setParent(this);
  viewer.setGeometry(rect());
  viewer.setVisible(true);
  m_pictureTimer->setSingleShot(true);
  connect(m_pictureTimer, &QTimer::timeout, this, &ViewPanes::drawPictures);
  connect(&viewer, &OcctViewer::sceneContentChanged, this, &ViewPanes::picturesDue);
  connect(&viewer, &OcctViewer::themeChanged, this, [this] {
    retitle();
    picturesDue();
  });
  connect(&viewer, &OcctViewer::cameraRested, this, [this] {
    if (m_multiple) {
      retitle(); // the active pane may have been turned
      logPanes();
    }
  });
}

ViewPanes* ViewPanes::of(const QWidget* viewer) {
  return viewer != nullptr ? qobject_cast<ViewPanes*>(viewer->parentWidget()) : nullptr;
}

QSize ViewPanes::sizeHint() const { return m_viewer.sizeHint(); }

QSize ViewPanes::minimumSizeHint() const { return m_viewer.minimumSizeHint().expandedTo(m_viewer.minimumSize()); }

std::vector<sketch::Sketch3dPane*> ViewPanes::panes() const {
  return std::vector<sketch::Sketch3dPane*>(m_panes.begin(), m_panes.end());
}

void ViewPanes::open() {
  if (m_multiple) {
    return;
  }
  m_before = m_viewer.takePaneCamera();
  m_multiple = true;
  m_held = Qt::NoButton;
  m_viewer.setInPanes(true);
  // Before the sketch's filter, which keeps the presses its tools take.
  m_viewer.installEventFilter(this);
  for (ViewPane* pane : m_panes) {
    pane->m_camera = PaneCamera();
    pane->m_picture = QImage();
    pane->show();
  }
  emit multipleChanged(true); // the cards leave the panes their room
  // Each camera is fitted with the view over its pane, whose size and cards
  // the fit reads. The isometric pane comes last and is the active one: it
  // shows what the single view most often did.
  for (int i = 0; i < kPanes; ++i) {
    m_active = i;
    layoutPanes();
    const PaneView& view = paneViews()[static_cast<std::size_t>(i)];
    m_panes[static_cast<std::size_t>(i)]->m_camera =
        m_viewer.paneCameraAlong(view.direction, view.up, view.perspective);
  }
  m_viewer.showPaneCamera(m_panes[static_cast<std::size_t>(m_active)]->m_camera);
  retitle();
  for (QLabel* title : m_titles) {
    title->show();
  }
  update();
  picturesDue();
  qDebug().noquote() << QStringLiteral("Multiple Viewports on");
  emit activeChanged(m_active);
}

void ViewPanes::close() {
  if (!m_multiple) {
    return;
  }
  m_viewer.takePaneCamera(); // a glide of the pane ends in it
  m_multiple = false;
  m_viewer.removeEventFilter(this);
  m_viewer.setInPanes(false);
  m_pictureTimer->stop();
  for (std::size_t i = 0; i < m_panes.size(); ++i) {
    m_panes[i]->hide();
    m_panes[i]->m_picture = QImage();
    m_titles[i]->hide();
  }
  layoutPanes();
  m_viewer.showPaneCamera(m_before);
  m_before = PaneCamera();
  m_logged.clear();
  update();
  qDebug().noquote() << QStringLiteral("Multiple Viewports off: the view before them is back");
  emit multipleChanged(false);
}

void ViewPanes::activate(int index, const QString& how) {
  if (!m_multiple || m_switching || index == m_active || index < 0 || index >= kPanes) {
    return;
  }
  m_switching = true;
  const auto done = qScopeGuard([this] { m_switching = false; });
  ViewPane& left = *m_panes[static_cast<std::size_t>(m_active)];
  left.m_camera = m_viewer.takePaneCamera();
  if (!headlessUiTest()) {
    drawPicture(left); // before the view uncovers it
  }
  m_active = index;
  layoutPanes();
  m_viewer.showPaneCamera(m_panes[static_cast<std::size_t>(index)]->m_camera);
  retitle();
  update();
  qDebug().noquote() << QStringLiteral("Active viewport: %1 (%2)")
                            .arg(m_panes[static_cast<std::size_t>(index)]->paneKey(), how);
  emit activeChanged(index);
}

void ViewPanes::setCovering(ViewCovering covering) {
  m_covering = std::move(covering);
  m_covered = true;
  // The view in its place first: what it does with the cards reads its size.
  layoutPanes();
}

void ViewPanes::setPaneArea(const QRect& free, const QRect& whole) {
  m_free = free;
  m_whole = whole;
}

void ViewPanes::coverViewer() {
  if (!m_covered) {
    return; // no cards over this area (Docked)
  }
  // In the order the view reads them: its hint is placed by the last.
  if (!m_multiple) {
    m_viewer.setCubeRoom(m_covering.cubeRoom, m_covering.cubeCards);
    m_viewer.setMessageRow(m_covering.messageRow);
    m_viewer.setOverlayInsets(m_covering.insets, m_covering.cubeInsets);
    m_viewer.setCoveredRects(m_covering.covered);
    m_viewer.setTopCards(m_covering.topCards, m_covering.topBottom);
    m_viewer.setCardSlots(m_covering.cardSlots);
    return;
  }
  const QRect cell = m_viewer.geometry();
  QRect room = m_covering.cubeRoom.intersected(cell).translated(-cell.topLeft());
  if (room.isEmpty()) {
    room = QRect(QPoint(0, 0), cell.size());
  }
  std::vector<CubeCard> cards;
  for (const CubeCard& card : m_covering.cubeCards) {
    const QRect part = card.rect.intersected(cell);
    if (!part.isEmpty()) {
      cards.push_back({card.name, part.translated(-cell.topLeft())});
    }
  }
  m_viewer.setCubeRoom(room, std::move(cards));
  m_viewer.setMessageRow(0); // the panes end above it
  m_viewer.setOverlayInsets(insideCell(m_covering.insets, cell, size()),
                            insideCell(m_covering.cubeInsets, cell, size()));
  m_viewer.setCoveredRects(insideCell(m_covering.covered, cell));
  m_viewer.setTopCards(insideCell(m_covering.topCards, cell), std::max(0, m_covering.topBottom - cell.top()));
  m_viewer.setCardSlots(insideCell(m_covering.cardSlots, cell));
}

void ViewPanes::layoutPanes() {
  if (!m_multiple) {
    m_viewer.setGeometry(rect());
    m_viewer.updateCubeShown();
    coverViewer();
    return;
  }
  QRect area = rect();
  if (m_whole.isValid()) {
    area = m_whole.intersected(rect());
    const int titles = QFontMetrics(font()).height() + 8;
    const QRect free = m_free.intersected(area);
    if (free.width() >= 2 * kLeastWidth + kGap && free.height() >= 2 * (kLeastHeight + titles) + kGap) {
      area = free;
    }
  }
  // All of one size: the view keeps its own as it moves between them.
  const int titleHeight = QFontMetrics(font()).height() + 8;
  const int width = std::max(1, (area.width() - kGap) / 2);
  const int height = std::max(1, (area.height() - kGap) / 2);
  bool resized = false;
  for (std::size_t i = 0; i < m_panes.size(); ++i) {
    const PaneView& view = paneViews()[i];
    const QRect cell(area.left() + view.column * (width + kGap), area.top() + view.row * (height + kGap), width,
                     height);
    m_cells[i] = cell;
    m_titles[i]->setGeometry(cell.left() + kFrame, cell.top() + kFrame, std::max(1, width - 2 * kFrame), titleHeight);
    const QRect inside(cell.left() + kFrame, cell.top() + kFrame + titleHeight, std::max(1, width - 2 * kFrame),
                       std::max(1, height - 2 * kFrame - titleHeight));
    resized = resized || m_panes[i]->size() != inside.size();
    m_panes[i]->setGeometry(inside);
  }
  m_viewer.setGeometry(m_panes[static_cast<std::size_t>(m_active)]->geometry());
  m_viewer.updateCubeShown(); // none in a pane too small for it
  m_viewer.raise();
  coverViewer();
  if (resized) {
    retitle(); // shortened to the new width
    picturesDue();
  }
  update();
}

QString ViewPanes::titleOf(const PaneCamera& pane) const {
  if (pane.camera.IsNull()) {
    return QString();
  }
  // By where the pane looks now: one the user turned is no longer the view
  // it opened as.
  const gp_Dir direction = pane.camera->Direction();
  const auto along = [&direction](double x, double y, double z) {
    return direction.IsEqual(gp_Dir(x, y, z), 1.0e-4);
  };
  if (along(0, 0, -1)) {
    return tr("Top View (XY Plane)");
  }
  if (along(0, 0, 1)) {
    return tr("Bottom View (XY Plane)");
  }
  if (along(0, 1, 0)) {
    return tr("Front View (XZ Plane)");
  }
  if (along(0, -1, 0)) {
    return tr("Back View (XZ Plane)");
  }
  if (along(-1, 0, 0)) {
    return tr("Right View (YZ Plane)");
  }
  if (along(1, 0, 0)) {
    return tr("Left View (YZ Plane)");
  }
  const bool perspective = !pane.camera->IsOrthographic();
  if (direction.IsEqual(isometricViewDirection(), 1.0e-4)) {
    return perspective ? tr("Isometric View (3D Perspective)") : tr("Isometric View (3D Orthographic)");
  }
  return perspective ? tr("Turned View (3D Perspective)") : tr("Turned View (3D Orthographic)");
}

void ViewPanes::retitle() {
  if (!m_multiple) {
    return;
  }
  for (std::size_t i = 0; i < m_titles.size(); ++i) {
    const bool active = static_cast<int>(i) == m_active;
    PaneCamera shown = m_panes[i]->m_camera;
    if (active) {
      shown.camera = m_viewer.viewCamera();
    }
    QLabel& title = *m_titles[i];
    const QString whole = titleOf(shown);
    title.setAccessibleName(active ? tr("%1, active viewport").arg(whole) : whole);
    QFont font = this->font();
    font.setBold(active);
    title.setFont(font);
    title.setText(QFontMetrics(font).elidedText(whole, Qt::ElideRight, std::max(1, title.width() - 8)));
    title.setToolTip(title.text() == whole ? QString() : whole);
    QPalette colors = palette();
    colors.setColor(QPalette::Window, active ? accentColor(palette()) : themeColor(ColorRole::Surface, palette()));
    colors.setColor(QPalette::WindowText, active ? accentTextColor(palette()) : themeColor(ColorRole::Text, palette()));
    title.setPalette(colors);
  }
}

void ViewPanes::picturesDue() {
  if (!m_multiple || m_drawing || headlessUiTest()) {
    return;
  }
  if (!m_pictureTimer->isActive()) {
    // At once; a scene that is slow to draw leaves the input its turns.
    m_pictureTimer->start(m_drawnMs <= kQuickMs ? 0 : static_cast<int>(std::min(m_drawnMs, kMostWaitMs)));
  }
}

void ViewPanes::drawPicture(ViewPane& pane) {
  // The view's own redraw that a picture asks for is no change of the scene.
  m_drawing = true;
  const auto done = qScopeGuard([this] { m_drawing = false; });
  QImage picture = m_viewer.panePicture(pane.m_camera, pane.size());
  if (!picture.isNull()) {
    pane.m_picture = std::move(picture);
    pane.update();
  }
}

void ViewPanes::drawPictures() {
  if (!m_multiple || !m_viewer.isVisible()) {
    return;
  }
  if (BusyTurns::active()) {
    // No half-drawn scene, as the view's own frames (mitcad#5372).
    BusyTurns::afterScope(this, QStringLiteral("viewports"), [this] { picturesDue(); });
    return;
  }
  QElapsedTimer clock;
  clock.start();
  for (std::size_t i = 0; i < m_panes.size(); ++i) {
    if (static_cast<int>(i) != m_active) {
      drawPicture(*m_panes[i]);
    }
  }
  m_drawnMs = clock.elapsed();
  if (uiPlacesLogged()) {
    qDebug().noquote() << QStringLiteral("Viewport pictures drawn");
  }
  logPanes();
}

void ViewPanes::logPanes() {
  if (!uiPlacesLogged() || !m_multiple) {
    return;
  }
  // Where each pane is in the window, for UI tests.
  QStringList lines;
  for (std::size_t i = 0; i < m_panes.size(); ++i) {
    const ViewPane& pane = *m_panes[i];
    const QPoint middle = pane.mapTo(window(), pane.rect().center());
    PaneCamera shown = pane.m_camera;
    if (static_cast<int>(i) == m_active) {
      shown.camera = m_viewer.viewCamera();
    }
    lines << QStringLiteral("Viewport %1 at %2,%3 size %4x%5%6: %7")
                 .arg(pane.paneKey())
                 .arg(middle.x())
                 .arg(middle.y())
                 .arg(pane.width())
                 .arg(pane.height())
                 .arg(static_cast<int>(i) == m_active ? QStringLiteral(", active") : QString(), titleOf(shown));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_logged) {
    return;
  }
  m_logged = logged;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

bool ViewPanes::paneInput(ViewPane& pane, QEvent* event) {
  if (!m_multiple || m_switching) {
    return false;
  }
  const QEvent::Type type = event->type();
  // A drag in the view keeps it in its pane; what comes here meanwhile is
  // the drag's. So are the moves and the release after a press that came
  // here with no move before it, which Qt gives to this pane.
  if (type == QEvent::MouseMove && static_cast<QMouseEvent*>(event)->buttons() == Qt::NoButton) {
    m_held = Qt::NoButton; // let go where the view did not see it
  }
  if (m_held == Qt::NoButton) {
    activate(pane.m_index, QStringLiteral("the pointer"));
    if (type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick) {
      // With no move before it (a touch screen): the view and the sketch
      // learn where the pointer is from its moves.
      const auto* press = static_cast<const QMouseEvent*>(event);
      QMouseEvent move(QEvent::MouseMove, press->position(), press->scenePosition(), press->globalPosition(),
                       Qt::NoButton, Qt::NoButton, press->modifiers(), press->pointingDevice());
      forward(pane, &move);
      if ((m_viewer.focusPolicy() & Qt::ClickFocus) != 0) {
        m_viewer.setFocus(Qt::MouseFocusReason); // as a press in the view gives it
      }
    }
  }
  forward(pane, event);
  return true;
}

void ViewPanes::paneLeft(const ViewPane& pane) {
  // The view came under the pointer by the pane's own event, so that the
  // pointer's way out is told to the pane: without it a tool would keep the
  // snap of the place left while values are typed in a card. On the way from
  // the pane to the view itself, the view's next move says where it is. A
  // drag goes on outside the view.
  if (!m_multiple || m_switching || m_held != Qt::NoButton || pane.m_index != m_active) {
    return;
  }
  QEvent leave(QEvent::Leave);
  QCoreApplication::sendEvent(&m_viewer, &leave);
}

void ViewPanes::forward(const ViewPane& pane, QEvent* event) {
  const auto inView = [this, &pane](const QPointF& at) {
    return at + QPointF(pane.pos()) - QPointF(m_viewer.pos());
  };
  if (event->type() == QEvent::Wheel) {
    const auto* wheel = static_cast<const QWheelEvent*>(event);
    QWheelEvent copy(inView(wheel->position()), wheel->globalPosition(), wheel->pixelDelta(), wheel->angleDelta(),
                     wheel->buttons(), wheel->modifiers(), wheel->phase(), wheel->inverted(), wheel->source(),
                     wheel->pointingDevice());
    QCoreApplication::sendEvent(&m_viewer, &copy);
    return;
  }
  const auto* mouse = static_cast<const QMouseEvent*>(event);
  QMouseEvent copy(mouse->type(), inView(mouse->position()), mouse->scenePosition(), mouse->globalPosition(),
                   mouse->button(), mouse->buttons(), mouse->modifiers(), mouse->pointingDevice());
  copy.setTimestamp(mouse->timestamp());
  QCoreApplication::sendEvent(&m_viewer, &copy);
}

bool ViewPanes::eventFilter(QObject* watched, QEvent* event) {
  if (watched == &m_viewer) {
    switch (event->type()) {
    case QEvent::MouseButtonPress:
    case QEvent::MouseButtonDblClick:
    case QEvent::MouseButtonRelease:
    case QEvent::MouseMove:
      m_held = static_cast<QMouseEvent*>(event)->buttons();
      break;
    case QEvent::WindowDeactivate:
    case QEvent::Hide:
      m_held = Qt::NoButton; // the release goes elsewhere
      break;
    case QEvent::Show:
    case QEvent::DevicePixelRatioChange:
      picturesDue(); // not drawn while it was hidden, or another scale
      break;
    default:
      break;
    }
  }
  return QWidget::eventFilter(watched, event);
}

void ViewPanes::paintEvent(QPaintEvent* /*event*/) {
  if (!m_multiple) {
    return; // the view fills the area
  }
  QPainter painter(this);
  painter.fillRect(rect(), m_viewer.sketchHaloColor());
  for (std::size_t i = 0; i < m_cells.size(); ++i) {
    painter.fillRect(m_cells[i], static_cast<int>(i) == m_active ? accentColor(palette())
                                                                : themeColor(ColorRole::Line, palette()));
  }
}

void ViewPanes::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  layoutPanes();
}

void ViewPanes::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::FontChange && m_multiple) {
    layoutPanes();
    retitle();
  } else if (event->type() == QEvent::PaletteChange && m_multiple) {
    retitle();
    update();
  }
}

} // namespace mitcad
