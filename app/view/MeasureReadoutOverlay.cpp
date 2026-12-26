// SPDX-License-Identifier: MIT
// Measure's live readout over the view (mitcad#3551, GitHub mitcad/Mitcad#1200;
// app/COMMANDS.md "Measure's readout in the view"): OcctViewer's
// setMeasureReadout and the overlay that draws the components' lines, the
// marks and the callouts, and takes the mouse on them.
#include "MeasureReadoutOverlay.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QClipboard>
#include <QContextMenuEvent>
#include <QEvent>
#include <QFont>
#include <QGuiApplication>
#include <QHelpEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QSettings>
#include <QStringList>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../framework/AlignedValues.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Theme.hpp"
#include "ViewToolTip.hpp"

namespace mitcad {
namespace {

// The pointer this close to a line (pixels) hovers it.
constexpr double kLineReach = 8.0;
// A callout's rows take the pointer this far around them.
constexpr double kRowReach = 3.0;
// A press moved this far (pixels) is a drag.
constexpr double kDragStart = 4.0;
// The room inside a tag or a value field and between rows.
constexpr double kPad = 4.0;
constexpr double kRowGap = 2.0;
constexpr double kRadius = 4.0;
// The lines: the components' a little thinner than the distance's 2 px,
// over a halo of the background's tone; both wider while hovered.
constexpr double kLineWidth = 1.5;
constexpr double kLineHoverWidth = 2.5;
constexpr double kHaloWidth = 4.5;
constexpr double kHaloHoverWidth = 7.0;

QString settingsKey() { return QStringLiteral("measure/show_components"); }

// WCAG's relative luminance and contrast ratio.
double channel(double c) { return c <= 0.03928 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); }
double luminance(const QColor& c) {
  return 0.2126 * channel(c.redF()) + 0.7152 * channel(c.greenF()) + 0.0722 * channel(c.blueF());
}
double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

// The theme's text of the light or the dark side, whichever reads better
// on `fill` (a name tag on an axis color: dark text on the green).
QColor textOn(const QColor& fill) {
  const QColor dark = viewColor(ColorRole::Text, false);
  const QColor light = viewColor(ColorRole::Text, true);
  return contrast(dark, fill) >= contrast(light, fill) ? dark : light;
}

} // namespace

bool measureComponentsSetting() {
  QSettings settings;
  return settings.value(settingsKey(), true).toBool();
}

void setMeasureComponentsSetting(bool shown) {
  QSettings settings;
  settings.setValue(settingsKey(), shown);
}

void OcctViewer::setMeasureReadout(const MeasureReadout& readout, MeasureReadoutActions actions) {
  if (m_measureReadoutOverlay == nullptr) {
    if (readout.empty()) {
      return;
    }
    m_measureReadoutOverlay = new MeasureReadoutOverlay(this);
  }
  m_measureReadoutOverlay->set(readout, std::move(actions));
}

void OcctViewer::setMeasureReadoutHovered(const QString& key) {
  if (m_measureReadoutOverlay != nullptr) {
    m_measureReadoutOverlay->setHovered(key);
  }
}

void OcctViewer::setMeasureComponentsShown(bool shown) {
  if (m_measureReadoutOverlay != nullptr) {
    m_measureReadoutOverlay->setComponentsShown(shown);
  }
}

QRectF OcctViewer::readoutArea() const {
  const QRectF free = freeArea();
  return free.isEmpty() ? QRectF(rect()) : free;
}

std::vector<QRectF> OcctViewer::readoutObstacles() const {
  std::vector<QRectF> controls;
  // The cube's corner: the cube itself (drawn by the view, no widget) and
  // the native controls OCCT draws around it (mitcad#5504).
  const QRectF cube = cubeArea();
  if (!cube.isEmpty()) {
    controls.push_back(cube);
  }
  // The view's own widgets shown over it: its Home, Pan and Zoom buttons,
  // the cube's arrows and handle, the version watermark, a banner. An
  // overlay as large as the view (this readout's, the annotations') draws
  // over all of it and is not in the way; a menu or a tooltip is a window
  // of its own.
  const double half = 0.5 * static_cast<double>(width()) * static_cast<double>(height());
  const QList<QWidget*> children = findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly);
  for (const QWidget* child : children) {
    if (child == m_measureReadoutOverlay || child->isWindow() || !child->isVisible()) {
      continue;
    }
    const QRect box = child->geometry();
    if (box.isEmpty() || static_cast<double>(box.width()) * static_cast<double>(box.height()) > half) {
      continue;
    }
    controls.emplace_back(box);
  }
  // The cards floating over the view (the free area keeps off most of them
  // already; a view nearly all covered keeps the whole view).
  for (const QRect& card : coveredRects()) {
    controls.emplace_back(card);
  }
  return controls;
}

std::vector<QPolygonF> OcctViewer::readoutBodies() const {
  std::vector<QPolygonF> outlines;
  const QRectF view(rect());
  for (const auto& [key, entry] : m_bodies) {
    // The bodies shown solid, as shownBounds takes them.
    if (entry.object.IsNull() || entry.ghosted || entry.style != BodyDisplay::Style::Normal ||
        !m_context->IsDisplayed(entry.object)) {
      continue;
    }
    // Its box as placed, kept with it (placedBox).
    const Bnd_Box& box = placedBox(entry);
    if (box.IsVoid()) {
      continue;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    std::vector<QPointF> corners;
    corners.reserve(8);
    for (const double x : {x0, x1}) {
      for (const double y : {y0, y1}) {
        for (const double z : {z0, z1}) {
          corners.push_back(toWidgetF(gp_Pnt(x, y, z)));
        }
      }
    }
    QPolygonF outline = screenOutline(std::move(corners));
    if (outline.size() >= 3 && outline.boundingRect().intersects(view)) {
      outlines.push_back(std::move(outline));
    }
  }
  return outlines;
}

MeasureReadoutOverlay::MeasureReadoutOverlay(OcctViewer* viewer)
    : QWidget(viewer), m_viewer(viewer), m_componentsShown(measureComponentsSetting()) {
  setObjectName(QStringLiteral("measureReadoutOverlay"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  setAttribute(Qt::WA_TranslucentBackground);
  setFocusPolicy(Qt::NoFocus);
  hide();
  viewer->installEventFilter(this);
  // The camera moved (a frame was drawn): the readout follows its points.
  connect(viewer, &OcctViewer::viewChanged, this, [this] {
    if (isVisible()) {
      follow();
    }
  });
  connect(viewer, &OcctViewer::backgroundToneChanged, this, [this] { update(); });
  connect(viewer, &OcctViewer::navigationFinished, this, [this] {
    if (isVisible()) {
      logPlaces(layout());
    }
  });
}

void MeasureReadoutOverlay::set(const MeasureReadout& readout, MeasureReadoutActions actions) {
  if (!readout.empty() && readout.identity != m_identity) {
    // Another measurement: its callouts placed afresh. The same one shown
    // again (the panel's answer again after the preview was taken away)
    // keeps where they were and where they were dragged.
    m_kept.clear();
    m_dragged.clear();
    m_identity = readout.identity;
  }
  const bool logged = !(readout.empty() && m_readout.empty());
  m_readout = readout;
  m_actions = std::move(actions);
  m_pressed = -1;
  m_dragging = false;
  // The panel's rows come again with it, none of them hovered yet.
  if (!m_hovered.isEmpty()) {
    m_hovered.clear();
    qDebug().noquote() << QStringLiteral("Measure readout hovered: none");
  }
  if (logged) {
    logReadout();
  }
  if (m_readout.empty()) {
    if (m_hand) {
      m_hand = false;
      m_viewer->restoreCursor();
    }
    m_loggedPlaces.clear();
    hide();
    return;
  }
  show();
  lower(); // under the view's own buttons and cards
  if (geometry() != m_viewer->rect()) {
    setGeometry(m_viewer->rect());
  }
  m_laid = layout();
  logPlaces(m_laid);
  update();
}

void MeasureReadoutOverlay::setHovered(const QString& key) {
  if (key == m_hovered) {
    return;
  }
  m_hovered = key;
  update();
}

void MeasureReadoutOverlay::setComponentsShown(bool on) {
  if (on == m_componentsShown) {
    return;
  }
  m_componentsShown = on;
  qDebug().noquote() << QStringLiteral("Measure readout components %1")
                            .arg(on ? QStringLiteral("shown") : QStringLiteral("hidden"));
  if (isVisible()) {
    m_laid = layout();
    logPlaces(m_laid);
    update();
  }
}

bool MeasureReadoutOverlay::shown(const MeasureCallout& callout) const {
  if (callout.component && !m_componentsShown) {
    return false;
  }
  return std::any_of(callout.rows.begin(), callout.rows.end(),
                     [this](const MeasureReadoutRow& row) { return shown(row); });
}

bool MeasureReadoutOverlay::shown(const MeasureReadoutRow& row) const { return m_componentsShown || !row.component; }

MeasureReadoutOverlay::Layout MeasureReadoutOverlay::layout() {
  Layout laid;
  const QRectF area = m_viewer->readoutArea();
  if (m_componentsShown) {
    for (std::size_t i = 0; i < m_readout.segments.size(); ++i) {
      const MeasureSegment& segment = m_readout.segments[i];
      laid.lines.push_back({i, m_viewer->toWidgetF(segment.from), m_viewer->toWidgetF(segment.to)});
    }
  }
  if (m_readout.first) {
    laid.first = m_viewer->toWidgetF(*m_readout.first);
  }
  if (m_readout.second) {
    laid.second = m_viewer->toWidgetF(*m_readout.second);
  }
  // Each callout's size at the app font: the names in a column of tags,
  // the values beside them on one decimal axis (mitcad#4540); each value
  // under its name where the view is too narrow for both (nothing is
  // dropped).
  const QFont font = this->font();
  std::vector<CalloutBox> boxes;
  for (std::size_t c = 0; c < m_readout.callouts.size(); ++c) {
    const MeasureCallout& callout = m_readout.callouts[c];
    if (!shown(callout)) {
      continue;
    }
    LaidCallout placed;
    placed.callout = c;
    placed.anchor = m_viewer->toWidgetF(callout.anchor);
    std::vector<MeasureReadoutRow> rows;
    for (std::size_t r = 0; r < callout.rows.size(); ++r) {
      if (!shown(callout.rows[r])) {
        continue;
      }
      rows.push_back(callout.rows[r]);
      LaidRow row;
      row.row = r;
      placed.rows.push_back(row);
    }
    const CalloutRowsLayout rowsLaid = layoutCalloutRows(rows, font, area.width() - 8.0, kPad, kRowGap);
    placed.stacked = rowsLaid.stacked;
    placed.tagWidth = rowsLaid.tagWidth;
    placed.line = rowsLaid.line;
    placed.block = rowsLaid.block;
    boxes.push_back({callout.key, placed.anchor, rowsLaid.size});
    laid.callouts.push_back(placed);
  }
  // Off the part: away from the middle of the measured points.
  QPointF away;
  if (laid.first && laid.second) {
    away = (*laid.first + *laid.second) / 2.0;
  } else if (!boxes.empty()) {
    for (const CalloutBox& box : boxes) {
      away += box.anchor;
    }
    away /= static_cast<double>(boxes.size());
    away += QPointF(-1.0, 1.0); // a single anchor: its callout up and right
  }
  QHash<QString, QPointF> dragged = m_dragged;
  if (m_dragging && m_pressed >= 0 && static_cast<std::size_t>(m_pressed) < m_readout.callouts.size()) {
    dragged.insert(m_readout.callouts[static_cast<std::size_t>(m_pressed)].key, m_pressOffset);
  }
  // Clear of the view's own controls (mitcad#5504): the cube's Pan and Zoom
  // buttons covered a pick's rows.
  laid.keepClear = m_viewer->readoutObstacles();
  // Off the bodies where there is room (mitcad#5664): a pick's callout
  // covered the rim it named, a component's the side of a body beside it.
  laid.bodies = m_viewer->readoutBodies();
  const std::vector<QRectF> rects = placeCallouts(boxes, area, away, m_kept, dragged, laid.keepClear, laid.bodies);
  for (std::size_t i = 0; i < laid.callouts.size() && i < rects.size(); ++i) {
    LaidCallout& placed = laid.callouts[i];
    placed.box = rects[i];
    const double tagWidth = placed.tagWidth;
    const double line = placed.line;
    double y = placed.box.top();
    for (LaidRow& row : placed.rows) {
      if (placed.stacked) {
        row.tag = QRectF(placed.box.left(), y, placed.box.width(), line);
        row.value = QRectF(placed.box.left(), y + line, placed.box.width(), line);
        row.box = row.tag.united(row.value);
        y += 2.0 * line + kRowGap;
      } else {
        row.tag = QRectF(placed.box.left(), y, tagWidth, line);
        row.value = QRectF(placed.box.left() + tagWidth, y, placed.box.width() - tagWidth, line);
        row.box = row.tag.united(row.value);
        y += line + kRowGap;
      }
    }
  }
  return laid;
}

QString MeasureReadoutOverlay::hitAt(const QPointF& at, int* callout, QRectF* area) const {
  *callout = -1;
  // The callouts are over the lines; the last drawn on top.
  for (auto c = m_laid.callouts.rbegin(); c != m_laid.callouts.rend(); ++c) {
    const QRectF calloutReach = c->box.adjusted(-kRowReach, -kRowReach, kRowReach, kRowReach);
    if (!calloutReach.contains(at)) {
      continue;
    }
    *callout = static_cast<int>(c->callout);
    const MeasureCallout& shownCallout = m_readout.callouts[c->callout];
    for (const LaidRow& row : c->rows) {
      const QRectF rowReach = row.box.adjusted(-kRowReach, -kRowGap, kRowReach, kRowGap);
      if (rowReach.contains(at)) {
        if (area != nullptr) {
          // In the callout too: a row's reach may stand out of its box.
          *area = rowReach.intersected(calloutReach);
        }
        return shownCallout.rows[row.row].key;
      }
    }
    if (area != nullptr) {
      *area = calloutReach;
    }
    return shownCallout.rows.empty() ? QString() : shownCallout.rows.front().key;
  }
  double nearest = kLineReach;
  QString key;
  for (const LaidLine& line : m_laid.lines) {
    const double d = distanceToSegment(at, line.from, line.to);
    if (d <= nearest) {
      nearest = d;
      key = m_readout.segments[line.segment].key;
    }
  }
  return key;
}

bool MeasureReadoutOverlay::takesPress(const QPointF& at) const {
  if (!isVisible()) {
    return false;
  }
  int callout = -1;
  hitAt(at, &callout);
  return callout >= 0;
}

void MeasureReadoutOverlay::hover(const QString& key) {
  if (key == m_hovered) {
    return;
  }
  m_hovered = key;
  qDebug().noquote() << QStringLiteral("Measure readout hovered: %1").arg(key.isEmpty() ? QStringLiteral("none") : key);
  update();
  if (m_actions.hovered) {
    m_actions.hovered(key);
  }
}

void MeasureReadoutOverlay::copy(const MeasureReadoutRow& row, const QPoint& global) {
  // No parent, and this guarded: Measure may close while the menu's own
  // event loop runs.
  const QPointer<MeasureReadoutOverlay> self(this);
  const QString key = row.key;
  QMenu menu;
  QAction* copied = menu.addAction(QObject::tr("Copy"));
  // The value as a parameter later features use (mitcad#4708).
  QAction* make = nullptr;
  if (m_actions.offersParameter && m_actions.makeParameter && m_actions.offersParameter(row.key)) {
    make = menu.addAction(QObject::tr("Make Parameter…"));
    qDebug().noquote() << QStringLiteral("Context menu: Copy | Make Parameter…");
  } else {
    qDebug().noquote() << QStringLiteral("Context menu: Copy");
  }
  QAction* chosen = execMenu(&menu, global);
  if (self.isNull()) {
    return;
  }
  if (make != nullptr && chosen == make) {
    qDebug().noquote() << QStringLiteral("Measure readout %1: Make Parameter…").arg(key);
    // Copies: the call may replace this overlay's readout and actions.
    const auto call = m_actions.makeParameter;
    if (call) {
      call(key);
    }
    return;
  }
  if (chosen != copied) {
    return;
  }
  // The design's unit only, as the panel's row copies it (mitcad#4288).
  const QString value = withoutOtherUnit(row.value);
  if (QClipboard* clipboard = QGuiApplication::clipboard()) {
    clipboard->setText(value);
  }
  qDebug().noquote() << QStringLiteral("Measure readout copied %1: %2").arg(row.key, value);
}

bool MeasureReadoutOverlay::mouse(QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick: {
    m_swallowRelease = false;
    auto* press = static_cast<QMouseEvent*>(event);
    int callout = -1;
    const QString key = hitAt(press->position(), &callout);
    if (callout < 0) {
      return false; // a line or nothing: the view's pick or navigation
    }
    if (press->button() == Qt::RightButton) {
      m_swallowRelease = true;
      for (const MeasureReadoutRow& row : m_readout.callouts[static_cast<std::size_t>(callout)].rows) {
        if (row.key == key) {
          copy(row, press->globalPosition().toPoint());
          break;
        }
      }
      return true;
    }
    if (press->button() != Qt::LeftButton || event->type() == QEvent::MouseButtonDblClick) {
      m_swallowRelease = true;
      return true;
    }
    m_pressed = callout;
    m_pressAt = press->position();
    m_dragging = false;
    // Its offset from its anchor as placed now.
    m_pressOffset = QPointF();
    for (const LaidCallout& laid : m_laid.callouts) {
      if (static_cast<int>(laid.callout) == callout) {
        m_pressOffset = laid.box.center() - laid.anchor;
      }
    }
    return true;
  }
  case QEvent::MouseMove: {
    auto* move = static_cast<QMouseEvent*>(event);
    if (m_pressed < 0) {
      int callout = -1;
      const QString key = move->buttons() == Qt::NoButton ? hitAt(move->position(), &callout) : QString();
      hover(key);
      // A hand over a callout, which a drag moves.
      if ((callout >= 0) != m_hand) {
        m_hand = callout >= 0;
        if (m_hand) {
          m_viewer->setCursor(Qt::OpenHandCursor);
        } else {
          m_viewer->restoreCursor();
        }
      }
      return false; // the view still sees the move
    }
    const QPointF delta = move->position() - m_pressAt;
    if (!m_dragging && std::hypot(delta.x(), delta.y()) >= kDragStart) {
      m_dragging = true;
      m_viewer->setCursor(Qt::ClosedHandCursor);
    }
    if (m_dragging) {
      // Where it goes, from its offset when pressed.
      for (const LaidCallout& laid : m_laid.callouts) {
        if (static_cast<int>(laid.callout) == m_pressed) {
          m_pressOffset = laid.box.center() - laid.anchor + delta;
        }
      }
      m_pressAt = move->position();
      m_laid = layout();
      update();
    }
    return true;
  }
  case QEvent::MouseButtonRelease: {
    if (m_pressed < 0) {
      const bool taken = m_swallowRelease;
      m_swallowRelease = false;
      return taken;
    }
    const std::size_t pressed = static_cast<std::size_t>(m_pressed);
    if (m_dragging && pressed < m_readout.callouts.size()) {
      const QString key = m_readout.callouts[pressed].key;
      m_dragged.insert(key, m_pressOffset);
      qDebug().noquote() << QStringLiteral("Measure readout callout %1 dragged by %2,%3")
                                .arg(key)
                                .arg(std::lround(m_pressOffset.x()))
                                .arg(std::lround(m_pressOffset.y()));
    }
    m_pressed = -1;
    m_dragging = false;
    m_hand = false;
    m_viewer->restoreCursor();
    m_laid = layout();
    logPlaces(m_laid);
    update();
    return true;
  }
  case QEvent::ToolTip: {
    // The row's tooltip: what its value is (a Δ's subtraction order).
    auto* help = static_cast<QHelpEvent*>(event);
    int callout = -1;
    QRectF area;
    const QString key = hitAt(QPointF(help->pos()), &callout, &area);
    if (callout < 0) {
      return false;
    }
    for (const MeasureReadoutRow& row : m_readout.callouts[static_cast<std::size_t>(callout)].rows) {
      if (row.key == key && !row.tip.isEmpty()) {
        // Closed once the pointer leaves the row, never in the way of a
        // click (mitcad#4105).
        showViewToolTip(help->globalPos(), row.tip, m_viewer, area.toAlignedRect());
        return true;
      }
    }
    return false;
  }
  case QEvent::ContextMenu: {
    // The menu was asked for on the press already.
    auto* menu = static_cast<QContextMenuEvent*>(event);
    int callout = -1;
    hitAt(QPointF(menu->pos()), &callout);
    return callout >= 0;
  }
  default:
    return false;
  }
}

bool MeasureReadoutOverlay::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_viewer && isVisible()) {
    if (event->type() == QEvent::Resize) {
      follow();
    }
    if (event->type() == QEvent::Leave) {
      hover(QString());
      if (m_hand && m_pressed < 0) {
        m_hand = false;
        m_viewer->restoreCursor();
      }
    }
    if (mouse(event)) {
      return true;
    }
  }
  return QWidget::eventFilter(watched, event);
}

void MeasureReadoutOverlay::follow() {
  if (geometry() != m_viewer->rect()) {
    setGeometry(m_viewer->rect());
  }
  m_laid = layout();
  if (!m_viewer->isNavigating()) {
    logPlaces(m_laid);
  }
  update();
}

void MeasureReadoutOverlay::logReadout() const {
  QStringList lines;
  for (const MeasureSegment& segment : m_readout.segments) {
    lines << segment.key;
  }
  QStringList callouts;
  for (const MeasureCallout& callout : m_readout.callouts) {
    QStringList rows;
    for (const MeasureReadoutRow& row : callout.rows) {
      rows << QStringLiteral("%1 = %2").arg(row.name, row.value);
    }
    callouts << QStringLiteral("%1: %2").arg(callout.key, rows.join(QStringLiteral(", ")));
  }
  QString marks = QStringLiteral("no marks");
  if (m_readout.first && m_readout.second) {
    marks = QStringLiteral("marks 1 and 2");
  } else if (m_readout.first) {
    marks = QStringLiteral("mark 1"); // a first point on a face (mitcad#4114)
  }
  qDebug().noquote() << QStringLiteral("Measure readout: %1 lines (%2), %3 callouts (%4), %5, components %6")
                            .arg(lines.size())
                            .arg(lines.join(QStringLiteral(", ")))
                            .arg(callouts.size())
                            .arg(callouts.join(QStringLiteral(" | ")), marks,
                                 m_componentsShown ? QStringLiteral("shown") : QStringLiteral("hidden"));
}

void MeasureReadoutOverlay::logPlaces(const Layout& laid) {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList places;
  for (const LaidCallout& callout : laid.callouts) {
    const QPoint at = mapTo(window(), callout.box.center().toPoint());
    places << QStringLiteral("Measure readout callout %1 at %2,%3%4")
                  .arg(m_readout.callouts[callout.callout].key)
                  .arg(at.x())
                  .arg(at.y())
                  .arg(callout.stacked ? QStringLiteral(" (stacked)") : QString());
  }
  // Whether each callout keeps off the view's own controls (mitcad#5504).
  QStringList over;
  for (const LaidCallout& callout : laid.callouts) {
    const bool covered = std::any_of(laid.keepClear.begin(), laid.keepClear.end(),
                                     [&callout](const QRectF& control) { return callout.box.intersects(control); });
    if (covered) {
      over << m_readout.callouts[callout.callout].key;
    }
  }
  if (!laid.callouts.empty()) {
    places << (over.isEmpty() ? QStringLiteral("Measure readout callouts clear of the view's controls")
                              : QStringLiteral("Measure readout callouts over the view's controls: %1")
                                    .arg(over.join(QStringLiteral(", "))));
    // Whether every anchor and leader stays in sight (mitcad#5663).
    std::vector<CalloutBox> boxes;
    std::vector<QRectF> rects;
    for (const LaidCallout& callout : laid.callouts) {
      boxes.push_back({m_readout.callouts[callout.callout].key, callout.anchor, callout.box.size()});
      rects.push_back(callout.box);
    }
    QStringList covering;
    for (const std::size_t index : calloutsInTheWay(boxes, rects)) {
      covering << boxes[index].key;
    }
    places << (covering.isEmpty() ? QStringLiteral("Measure readout anchors and leaders in sight")
                                  : QStringLiteral("Measure readout anchors or leaders covered by: %1")
                                        .arg(covering.join(QStringLiteral(", "))));
  }
  // Whether each callout keeps off the shown bodies (mitcad#5664): those
  // over one, with how much of the callout lies over them.
  QStringList onBodies;
  for (const LaidCallout& callout : laid.callouts) {
    double area = 0.0;
    for (const QPolygonF& body : laid.bodies) {
      area += areaOver(callout.box, body);
    }
    const double own = callout.box.width() * callout.box.height();
    if (area > 0.0 && own > 0.0) {
      onBodies << QStringLiteral("%1 (%2%)")
                      .arg(m_readout.callouts[callout.callout].key)
                      .arg(qRound(100.0 * std::min(1.0, area / own)));
    }
  }
  if (!laid.callouts.empty()) {
    places << QStringLiteral("Measure readout over the bodies: %1")
                  .arg(onBodies.isEmpty() ? QStringLiteral("none") : onBodies.join(QStringLiteral(", ")));
  }
  const QString joined = places.join(QLatin1Char('\n'));
  if (joined == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = joined;
  for (const QString& place : std::as_const(places)) {
    qDebug().noquote() << place;
  }
}

void MeasureReadoutOverlay::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const bool dark = m_viewer->backgroundDark();
  const QColor halo = m_viewer->sketchHaloColor();
  // The components' lines over the bodies, each over its halo.
  for (const LaidLine& line : m_laid.lines) {
    const MeasureSegment& segment = m_readout.segments[line.segment];
    const bool hovered = !m_hovered.isEmpty() && segment.key == m_hovered;
    painter.setPen(QPen(halo, hovered ? kHaloHoverWidth : kHaloWidth, Qt::SolidLine, Qt::RoundCap));
    painter.drawLine(line.from, line.to);
    painter.setPen(QPen(viewColor(segment.role, dark), hovered ? kLineHoverWidth : kLineWidth, Qt::SolidLine,
                        Qt::RoundCap));
    painter.drawLine(line.from, line.to);
  }
  // "1" and "2" by the distance's points, in its color over a halo.
  QFont markFont = font();
  markFont.setBold(true);
  const QColor dimension = viewColor(ColorRole::SketchDimension, dark);
  const std::pair<const std::optional<QPointF>*, QString> marks[] = {{&m_laid.first, QStringLiteral("1")},
                                                                     {&m_laid.second, QStringLiteral("2")}};
  for (const auto& [at, label] : marks) {
    if (!*at) {
      continue;
    }
    QPainterPath text;
    text.addText(**at + QPointF(6.0, -6.0), markFont, label);
    painter.strokePath(text, QPen(halo, 3.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter.fillPath(text, dimension);
  }
  // The callouts on thin neutral leaders.
  const QColor leader = viewColor(ColorRole::TextSecondary, dark);
  const QColor field = viewColor(ColorRole::Raised, dark);
  const QColor ink = viewColor(ColorRole::Text, dark);
  QColor outline = leader;
  outline.setAlphaF(0.6f);
  const QColor hover = viewColor(ColorRole::Hover, dark);
  for (const LaidCallout& laid : m_laid.callouts) {
    const MeasureCallout& callout = m_readout.callouts[laid.callout];
    const QPointF end = calloutLeaderEnd(laid.anchor, laid.box);
    if (std::hypot(end.x() - laid.anchor.x(), end.y() - laid.anchor.y()) > 1.0) {
      painter.setPen(QPen(leader, 1.0));
      painter.drawLine(laid.anchor, end);
    }
    painter.setPen(Qt::NoPen);
    painter.setBrush(leader);
    painter.drawEllipse(laid.anchor, 2.0, 2.0);
    painter.setPen(QPen(outline, 1.0));
    painter.setBrush(field);
    painter.drawRoundedRect(laid.box, kRadius, kRadius);
    for (const LaidRow& row : laid.rows) {
      const MeasureReadoutRow& shownRow = callout.rows[row.row];
      const QColor tag = viewColor(shownRow.tag, dark);
      painter.setPen(Qt::NoPen);
      painter.setBrush(tag);
      painter.drawRoundedRect(row.tag.adjusted(1.0, 1.0, -1.0, -1.0), kRadius - 1.0, kRadius - 1.0);
      painter.setPen(textOn(tag));
      painter.drawText(row.tag.adjusted(kPad, 0.0, -kPad, 0.0), Qt::AlignLeft | Qt::AlignVCenter, shownRow.name);
      painter.setPen(ink);
      if (laid.stacked) {
        painter.drawText(row.value.adjusted(kPad, 0.0, -kPad, 0.0), Qt::AlignLeft | Qt::AlignVCenter,
                         shownRow.value);
      } else {
        // On the callout's decimal axis (mitcad#4540).
        drawAlignedValue(&painter, row.value.adjusted(kPad, 0.0, -kPad, 0.0), shownRow.value, font(), laid.block);
      }
      if (!m_hovered.isEmpty() && shownRow.key == m_hovered) {
        painter.setPen(QPen(hover, 2.0));
        painter.setBrush(Qt::NoBrush);
        painter.drawRoundedRect(row.box.adjusted(1.0, 1.0, -1.0, -1.0), kRadius, kRadius);
      }
    }
  }
}

} // namespace mitcad
