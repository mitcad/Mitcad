// SPDX-License-Identifier: MIT
#include "view/DatumHandles.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>

#include <QAction>
#include <QContextMenuEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPointer>
#include <QPainter>
#include <QPolygonF>
#include <QStringList>
#include <QtLogging>

#include <gp_Ax3.hxx>
#include <gp_Vec.hxx>

#include "../mcp/LogNames.hpp"
#include "OcctViewer.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Theme.hpp"

namespace mitcad {
namespace {

constexpr double kKnob = 9.0;  // a handle's side (a plane's) or diameter (an axis's), pixels
constexpr double kReach = 8.0; // how far from its middle a press takes a handle, pixels
constexpr double kMoveKnob = 13.0; // the move handle's diameter, pixels
constexpr int kMoveHandle = 4; // its index, after a plane's four corners
constexpr double kDragStart = 3.0; // pixels the pointer moves before a press drags

bool same(const gp_Pnt& a, const gp_Pnt& b) { return a.SquareDistance(b) <= 1e-18; }
bool same(const gp_Dir& a, const gp_Dir& b) { return a.IsEqual(b, 1e-12); }

} // namespace

bool DatumHandles::Target::operator==(const Target& other) const {
  return uid == other.uid && plane == other.plane && same(centre, other.centre) && same(xAxis, other.xAxis) &&
         same(yAxis, other.yAxis) && size == other.size && height == other.height && same(planeX, other.planeX) &&
         same(planeY, other.planeY) && offsetX == other.offsetX && offsetY == other.offsetY && stored == other.stored;
}

bool DatumHandles::Shape::operator==(const Shape& other) const {
  return same(centre, other.centre) && width == other.width && height == other.height && offsetX == other.offsetX &&
         offsetY == other.offsetY;
}

DatumHandles::DatumHandles(OcctViewer& viewer) : QWidget(&viewer), m_viewer(viewer) {
  setObjectName(QStringLiteral("datumHandles"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  resize(viewer.size());
  hide();
  m_filter.install(&viewer);
  connect(&viewer, &OcctViewer::viewChanged, this, [this] {
    if (m_target) {
      update();
      publish();
    }
  });
  // A card that comes over a handle or goes (the selection card): which
  // handles take a press there.
  connect(
      &viewer, &OcctViewer::coveredChanged, this,
      [this] {
        if (m_target) {
          publish();
        }
      },
      Qt::QueuedConnection);
}

// The view's handle areas need no clearing: they hold only while their owner
// exists (OcctViewer::setHandleAreas), and at the window's close the view is
// already gone when its children are deleted.
DatumHandles::~DatumHandles() = default;

void DatumHandles::setTarget(const std::optional<Target>& target) {
  if (m_drag >= 0 || m_pressed >= 0) {
    return; // the drag keeps its target until the release
  }
  if (target.has_value() == m_target.has_value() && (!target || *target == *m_target)) {
    return;
  }
  m_target = target;
  m_hover = -1;
  if (!m_target) {
    hide();
    m_viewer.clearHandleAreas(this);
    m_loggedPlaces.clear();
    return;
  }
  resize(m_viewer.size());
  show();
  raise();
  update();
  publish();
}

DatumHandles::Shape DatumHandles::drawnShape() const {
  Shape shape;
  if (m_target) {
    shape.centre = m_target->centre;
    shape.width = m_target->size;
    shape.height = m_target->height;
    shape.offsetX = m_target->offsetX;
    shape.offsetY = m_target->offsetY;
  }
  return shape;
}

std::vector<gp_Pnt> DatumHandles::handlePoints(const Shape& shape) const {
  std::vector<gp_Pnt> points;
  if (!m_target) {
    return points;
  }
  const gp_Vec x = gp_Vec(m_target->xAxis) * (shape.width / 2.0);
  if (!m_target->plane) {
    points.push_back(shape.centre.Translated(-x));
    points.push_back(shape.centre.Translated(x));
    return points;
  }
  const gp_Vec y = gp_Vec(m_target->yAxis) * (shape.height / 2.0);
  // Around the rectangle: (+x, +y), (-x, +y), (-x, -y), (+x, -y).
  points.push_back(shape.centre.Translated(x + y));
  points.push_back(shape.centre.Translated(y - x));
  points.push_back(shape.centre.Translated(-x - y));
  points.push_back(shape.centre.Translated(x - y));
  return points;
}

std::vector<QPointF> DatumHandles::places(const Shape& shape) const {
  std::vector<QPointF> points;
  for (const gp_Pnt& point : handlePoints(shape)) {
    points.push_back(m_viewer.toWidgetF(point));
  }
  if (!m_target || !m_target->plane) {
    return points;
  }
  const QPointF middle = m_viewer.toWidgetF(shape.centre);
  if (std::all_of(points.begin(), points.end(), [&middle](const QPointF& corner) {
        return std::hypot(corner.x() - middle.x(), corner.y() - middle.y()) > 2.0 * kReach;
      })) {
    points.push_back(middle);
  }
  return points;
}

int DatumHandles::handleAt(const QPointF& position) const {
  if (!m_target || isHidden()) {
    return -1;
  }
  const std::vector<QPointF> points = places(drawnShape());
  int best = -1;
  double bestDistance = kReach;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const QPointF at = points[i];
    const double distance = std::hypot(at.x() - position.x(), at.y() - position.y());
    if (distance <= bestDistance) {
      best = static_cast<int>(i);
      bestDistance = distance;
    }
  }
  return best;
}

std::optional<DatumHandles::Shape> DatumHandles::draggedTo(int index, const QPointF& position) const {
  if (!m_target || index < 0) {
    return std::nullopt;
  }
  Shape shape = drawnShape();
  // Rounded to a step that fits the zoom: a power of ten no finer than
  // about two pixels; a size never less than one step.
  const double perPixel = m_viewer.modelPerPixel(m_target->centre);
  const double step = std::pow(10.0, std::ceil(std::log10(std::max(perPixel * 2.0, 1e-6))));
  const auto rounded = [step](double value) { return std::round(value / step) * step; };
  if (!m_target->plane) {
    // The axis's point nearest to the pointer's ray: the line, centred
    // where the axis is drawn, reaches it.
    const auto ray = m_viewer.pointerRay(position);
    if (!ray) {
      return std::nullopt;
    }
    const gp_Vec along(m_target->xAxis);
    const gp_Vec look(ray->second);
    const gp_Vec apart(ray->first, m_target->centre);
    const double cosine = along.Dot(look);
    const double denominator = 1.0 - cosine * cosine;
    if (denominator < 1e-6) {
      return std::nullopt; // looking along the axis
    }
    const double t = (cosine * look.Dot(apart) - along.Dot(apart)) / denominator;
    shape.width = std::max(step, rounded(2.0 * std::abs(t)));
    shape.height = shape.width;
    return shape;
  }
  // Where the pointer's ray meets the plane.
  const gp_Ax3 frame(m_target->centre, m_target->xAxis.Crossed(m_target->yAxis), m_target->xAxis);
  const std::optional<gp_Pnt> at = m_viewer.planePoint(position, frame);
  if (!at) {
    return std::nullopt;
  }
  const gp_Vec planeX(m_target->planeX);
  const gp_Vec planeY(m_target->planeY);
  if (index == kMoveHandle) {
    // As far as the pointer went in the plane since the press.
    const std::optional<gp_Pnt> from = m_viewer.planePoint(m_pressAt, frame);
    if (!from) {
      return std::nullopt;
    }
    const gp_Vec by(*from, *at);
    shape.offsetX = rounded(m_target->offsetX + by.Dot(planeX));
    shape.offsetY = rounded(m_target->offsetY + by.Dot(planeY));
    shape.centre = m_target->centre.Translated(planeX * (shape.offsetX - m_target->offsetX) +
                                               planeY * (shape.offsetY - m_target->offsetY));
    return shape;
  }
  // The corner there, the opposite one where it is (handlePoints' order).
  const gp_Vec x = gp_Vec(m_target->xAxis) * (index == 0 || index == 3 ? 1.0 : -1.0);
  const gp_Vec y = gp_Vec(m_target->yAxis) * (index < 2 ? 1.0 : -1.0);
  const gp_Pnt opposite = m_target->centre.Translated(x * (-shape.width / 2.0) + y * (-shape.height / 2.0));
  const gp_Vec reach(opposite, *at);
  shape.width = std::max(step, rounded(reach.Dot(x)));
  shape.height = std::max(step, rounded(reach.Dot(y)));
  shape.centre = opposite.Translated(x * (shape.width / 2.0) + y * (shape.height / 2.0));
  const gp_Vec by(m_target->centre, shape.centre);
  shape.offsetX = m_target->offsetX + by.Dot(planeX);
  shape.offsetY = m_target->offsetY + by.Dot(planeY);
  return shape;
}

void DatumHandles::publish() {
  if (!m_target || isHidden()) {
    m_viewer.clearHandleAreas(this);
    return;
  }
  const std::vector<QPointF> points = places(drawnShape());
  std::vector<OcctViewer::HandleArea> areas;
  QStringList lines;
  const QString kind = m_target->plane ? QStringLiteral("corner") : QStringLiteral("end");
  // A handle outside the view or under a card over it (the selection card)
  // takes no press there: it is neither offered nor logged. The view's
  // covered places without these handles' own areas.
  m_viewer.clearHandleAreas(this);
  const QRectF inside(m_viewer.rect());
  for (std::size_t i = 0; i < points.size(); ++i) {
    const QPointF at = points[i];
    if (!inside.contains(at) || m_viewer.isCovered(at)) {
      continue;
    }
    OcctViewer::HandleArea area;
    area.line.append(at);
    area.reach = kReach;
    areas.push_back(area);
    const QPoint place = m_viewer.mapTo(m_viewer.window(), at.toPoint());
    if (m_target->plane && static_cast<int>(i) == kMoveHandle) {
      lines << QStringLiteral("Datum handle %1 move at %2,%3").arg(m_target->uid).arg(place.x()).arg(place.y());
      continue;
    }
    lines << QStringLiteral("Datum handle %1 %2 %3 at %4,%5")
                 .arg(m_target->uid, kind)
                 .arg(static_cast<int>(i) + 1)
                 .arg(place.x())
                 .arg(place.y());
  }
  m_viewer.setHandleAreas(this, std::move(areas));
  if (!uiPlacesLogged()) {
    return;
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_loggedPlaces) {
    return;
  }
  m_loggedPlaces = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void DatumHandles::paintEvent(QPaintEvent*) {
  if (!m_target) {
    return;
  }
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const QColor handle = viewColor(ColorRole::Handle, false);
  const QColor active = viewColor(ColorRole::Select, false);
  const QColor ink = viewColor(ColorRole::ViewInk, false);
  // While a drag lasts, the new outline: the rectangle or the line as the
  // release gives it.
  const Shape shape = m_drag >= 0 ? m_dragged : drawnShape();
  if (m_drag >= 0) {
    const std::vector<gp_Pnt> outline = handlePoints(shape);
    QPolygonF shown;
    for (const gp_Pnt& point : outline) {
      shown << m_viewer.toWidgetF(point);
    }
    QPen pen(active, 1.5, Qt::DashLine);
    painter.setPen(pen);
    painter.setBrush(Qt::NoBrush);
    if (m_target->plane) {
      painter.drawPolygon(shown);
    } else if (shown.size() == 2) {
      painter.drawLine(shown.at(0), shown.at(1));
    }
  }
  const std::vector<QPointF> points = places(shape);
  for (std::size_t i = 0; i < points.size(); ++i) {
    const QPointF at = points[i];
    const bool lit = static_cast<int>(i) == m_hover || static_cast<int>(i) == m_drag;
    painter.setPen(QPen(ink, 1.0));
    painter.setBrush(lit ? active : handle);
    if (m_target->plane && static_cast<int>(i) == kMoveHandle) {
      // Round, with a cross: it goes every way within the plane.
      painter.drawEllipse(at, kMoveKnob / 2.0, kMoveKnob / 2.0);
      const double arm = kMoveKnob / 2.0 - 2.5;
      painter.drawLine(at - QPointF(arm, 0.0), at + QPointF(arm, 0.0));
      painter.drawLine(at - QPointF(0.0, arm), at + QPointF(0.0, arm));
      continue;
    }
    const QRectF knob(at.x() - kKnob / 2.0, at.y() - kKnob / 2.0, kKnob, kKnob);
    if (m_target->plane) {
      painter.drawRect(knob);
    } else {
      painter.drawEllipse(knob);
    }
  }
}

void DatumHandles::showMenu(const QPoint& globalPosition) {
  if (!m_target) {
    return;
  }
  const QString uid = m_target->uid;
  QMenu menu(this);
  // The entry of its Browser row's and the view's menus (mitcad#8084).
  QAction* reset = menu.addAction(tr("Reset Size and Position"));
  // Only a size or a shift of its own can be cleared: without them it is
  // drawn fitted to what it is made from already.
  reset->setEnabled(m_target->stored);
  qDebug().noquote() << QStringLiteral("Context menu: %1%2")
                            .arg(reset->text(), m_target->stored ? QString() : QStringLiteral(" (disabled)"));
  const QPointer<DatumHandles> self(this);
  QAction* chosen = execMenu(&menu, globalPosition);
  if (self && chosen == reset) {
    qDebug().noquote() << QStringLiteral("Datum handle %1 size reset").arg(uid);
    emit resetRequested(uid);
  }
}

bool DatumHandles::eventFilter(QObject* watched, QEvent* event) {
  if (watched != &m_viewer) {
    return QWidget::eventFilter(watched, event);
  }
  if (event->type() == QEvent::Resize) {
    resize(m_viewer.size());
    return false;
  }
  if (isHidden() || !m_target) {
    return false;
  }
  // An exception must not leave a Qt event handler: a handle that cannot
  // be worked out (degenerate geometry) takes no events.
  try {
    return viewerEvent(event);
  } catch (const std::exception& e) {
    qWarning().noquote() << "Datum handles:" << logname::text(e.what());
    return false;
  }
}

bool DatumHandles::viewerEvent(QEvent* event) {
  switch (event->type()) {
  case QEvent::ContextMenu: {
    // A handle's own menu (mitcad#1827), not the view's.
    auto* e = static_cast<QContextMenuEvent*>(event);
    if (m_drag >= 0 || handleAt(QPointF(e->pos())) < 0) {
      return false;
    }
    m_menuPress = false;
    showMenu(e->globalPos());
    return true;
  }
  case QEvent::MouseButtonPress: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() == Qt::RightButton && m_drag < 0 && handleAt(e->position()) >= 0) {
      // The handle's menu comes with the context-menu event; the view does
      // not open its own for this click.
      m_menuPress = true;
      return true;
    }
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    const int at = handleAt(e->position());
    if (at < 0) {
      return false;
    }
    // A drag once the mouse moves; a click stays with the handle.
    m_pressed = at;
    m_pressAt = e->position();
    return true;
  }
  case QEvent::MouseMove: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (m_pressed >= 0 && m_drag < 0) {
      const QPointF moved = e->position() - m_pressAt;
      if (std::hypot(moved.x(), moved.y()) < kDragStart) {
        return true;
      }
      m_drag = m_pressed;
      m_dragged = drawnShape();
    }
    if (m_drag >= 0) {
      if (const std::optional<Shape> shape = draggedTo(m_drag, e->position())) {
        if (*shape != m_dragged) {
          m_dragged = *shape;
          update();
        }
      }
      return true;
    }
    const int hover = handleAt(e->position());
    if (hover != m_hover) {
      m_hover = hover;
      update();
    }
    return false; // the view's hover goes on
  }
  case QEvent::MouseButtonRelease: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() == Qt::RightButton && m_menuPress) {
      m_menuPress = false;
      return true;
    }
    if (e->button() != Qt::LeftButton || (m_pressed < 0 && m_drag < 0)) {
      return false;
    }
    const int dragged = m_drag;
    m_pressed = -1;
    m_drag = -1;
    update();
    if (dragged >= 0 && m_target && m_dragged != drawnShape()) {
      const QString uid = m_target->uid;
      const Shape shape = m_dragged;
      if (!m_target->plane) {
        qDebug().noquote() << QStringLiteral("Datum handle %1 resized to %2 mm").arg(uid).arg(shape.width, 0, 'g', 10);
        emit resized(uid, shape.width);
      } else if (dragged == kMoveHandle) {
        qDebug().noquote() << QStringLiteral("Datum handle %1 moved to %2, %3 mm")
                                  .arg(uid)
                                  .arg(shape.offsetX, 0, 'g', 10)
                                  .arg(shape.offsetY, 0, 'g', 10);
        emit moved(uid, shape.offsetX, shape.offsetY);
      } else {
        qDebug().noquote() << QStringLiteral("Datum handle %1 resized to %2 x %3 mm")
                                  .arg(uid)
                                  .arg(shape.width, 0, 'g', 10)
                                  .arg(shape.height, 0, 'g', 10);
        emit reshaped(uid, shape.width, shape.height, shape.offsetX, shape.offsetY);
      }
    }
    return true;
  }
  case QEvent::WindowBlocked:
    // A modal dialog took the input and with it the release: nothing set.
    m_pressed = -1;
    m_drag = -1;
    m_menuPress = false;
    update();
    return false;
  default:
    return false;
  }
}

} // namespace mitcad
