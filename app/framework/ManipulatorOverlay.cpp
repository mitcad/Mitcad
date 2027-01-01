// SPDX-License-Identifier: MIT
#include "ManipulatorOverlay.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <numeric>
#include <optional>
#include <utility>
#include <vector>

#include <QFontMetrics>
#include <QFontMetricsF>
#include <QHelpEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QStringList>
#include <QToolTip>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/PickList.hpp"
#include "../view/ViewToolTip.hpp"
#include "ClearBeside.hpp"
#include "ClearOfOrigin.hpp"
#include "Diagnostics.hpp"
#include "HandleStep.hpp"
#include "PointingMarker.hpp"
#include "Theme.hpp"
#include "ValueStep.hpp"
#include "ViewHintPlace.hpp"

namespace mitcad {
namespace {

// The fine step's modifier (ValueStep.hpp): Option on macOS, Ctrl elsewhere.
#ifdef Q_OS_MACOS
constexpr bool kMacKeys = true;
#else
constexpr bool kMacKeys = false;
#endif

// The handles' orange and the selection's blue for the one dragged or
// hovered; the ink of the boxes over the view (mitcad#1041). An
// axis-colored handle (Free Move's) dragged or hovered takes HandleActive
// instead, none of the axis colors (mitcad#1707: the selection's blue is
// close to the Z axis').
const QColor kHandleColor = viewColor(ColorRole::Handle, false);
const QColor kActiveColor = viewColor(ColorRole::Select, false);
const QColor kInk = viewColor(ColorRole::ViewInk, false);
// The fill of a value box (mitcad#656) and of a dragged value's box
// (mitcad#4638): near white over the view.
const QColor kBoxFill(0xff, 0xff, 0xff, 235);
// The dark halo under an arrow's or a ring's strokes and round its knob
// and head (mitcad#1581): the handle stays visible on a light and a dark
// background and over the highlighted bodies it moves.
const QColor kHalo = [] {
  QColor halo = viewColor(ColorRole::ViewInk, false);
  halo.setAlpha(175);
  return halo;
}();
// An arrow's or a ring's sizes in the view's pixels (Qt's
// device-independent ones: scaled by the screen's device pixel ratio): its
// length or radius, how far from it a press takes it, a ring's knob, and
// its strokes. Free Move's handles (Manipulator::large, mitcad#1581) are
// about 1.5 times larger, and their arrows 1.3 times as long as their
// rings' radius, so that each arrow's head lies outside the rings, where
// no ring's line covers it in a front or a top view (mitcad#1707); the
// other commands' keep the sizes they had, so that their handles take no
// click they did not take before (a BUILD side click flush with a part's
// end, beside a Profile's tilt ring).
struct HandleSize {
  double arrow;
  double ring;
  double grab;
  double knob;  // a ring's knob's radius
  double shaft; // an arrow's shaft
  double line;  // a ring's line, one more hovered or dragged
  double scale; // an arrow's head and knob
};
HandleSize sizeOf(const Manipulator& m) {
  return m.large ? HandleSize{130.0, 100.0, 12.0, 8.0, 4.5, 2.6, 1.5} : HandleSize{34.0, 70.0, 9.0, 6.0, 3.0, 1.8, 1.0};
}

// How far from its line a press takes an arrow; a square knob
// (Manipulator::square, mitcad#8224) half its size further, as a ring's knob,
// so that it wins over a ring's line that crosses it.
double arrowReach(const Manipulator& m) {
  const HandleSize size = sizeOf(m);
  return m.square ? size.grab + size.knob / 2.0 : size.grab;
}
// A plane handle's square (Manipulator::Kind::Plane, mitcad#5529): from
// `inner` to `outer` pixels out along both its axes from the point its
// values put it at; a press within `reach` of its outline takes it too.
// Near the middle (mitcad#5529): a ring about another axis, seen at an
// angle, is an ellipse whose narrow half is the ring's radius (100 px)
// times the cosine of its tilt (0.58 in an iso view, 58 px), so the
// square's middle (24 px out along both axes, 34 px from the middle in an
// iso view) is clear of every ring's reach there, and of the arrows'
// shafts (17 px) too.
struct PlaneSize {
  double inner;
  double outer;
  double reach;
};
PlaneSize planeSizeOf(const Manipulator& m) {
  return m.large ? PlaneSize{14.0, 34.0, 3.0} : PlaneSize{10.0, 24.0, 3.0};
}
constexpr double kToggleReach = 13.0; // a pattern's instance (P9)
// A pick target's dot (Manipulator::target, mitcad#7752): how far from it a
// press takes it, its radius (the smaller where the dots are close), how
// much further the chosen one's white ring reaches, and how near two are
// drawn that count as at one place.
constexpr double kTargetReach = 9.0;
constexpr double kTargetRadius = 5.0;
constexpr double kTargetRadiusLeast = 3.0;
constexpr double kTargetRing = 3.0;
constexpr double kSamePlace = 2.0;
constexpr double kHaloExtra = 2.5;    // the halo's width beyond a stroke
constexpr double kPi = 3.14159265358979323846;
// Seen edge-on (mitcad#1707): within 15 degrees of the view direction.
const double kEdgeOnSine = std::sin(15.0 * kPi / 180.0);
const double kEdgeOnCosine = std::cos(15.0 * kPi / 180.0);
const double kNameEndOnCosine = std::cos(10.0 * kPi / 180.0); // nameDrags
constexpr double kFaintOpacity = 0.4; // a handle seen edge-on, not hovered
constexpr double kPointerLength = kPointingMarkerLength; // a pointing marker's arrow (mitcad#2048)
// A pointing toggle's arrow (a Contour's outline flipped by a click,
// mitcad#3018): longer, and grabbed along its length.
constexpr double kTogglePointerLength = 40.0;
constexpr double kTogglePointerReach = 9.0;
constexpr double kHintPadding = 14.0; // the view hint's text from its pill's ends
// A zone's name (ViewZone::label): right of its corner, a strip of the
// zone's colour at its left, room for the two small arrows of one that
// drags, and between two of them; the zone's opacity while it is lit.
constexpr double kNameGap = 15.0;
constexpr double kNameStrip = 4.0;
constexpr double kNameGrip = 13.0;
constexpr double kNameSpace = 3.0;
constexpr float kLitZone = 0.30F;

// A numbered toggle's dot (mitcad#3379), as large as its text needs.
double numberedDotRadius(const QFontMetrics& font, const QString& number) {
  const QRectF text = font.boundingRect(number);
  return std::max(9.0, std::hypot(text.width(), text.height()) / 2.0 + 3.0);
}

// A pick's marker's dot (mitcad#3467) with its ring and halo.
constexpr double kPickDotRadius = 9.5;

// A toggle that is a dot with a text in it.
bool isNumberedDot(const Manipulator& m) {
  return m.kind == Manipulator::Kind::Toggle && !m.text.isEmpty() && !m.pointing;
}

// A toggle that is a pick target (mitcad#7752).
bool isTarget(const Manipulator& m) {
  return m.kind == Manipulator::Kind::Toggle && !m.target.isEmpty() && !m.pointing;
}

// The line from what a numbered dot is about to the dot (mitcad#7196): thin
// and in the dot's outline, on a light edge just wide enough to be seen on a
// dark background, so that it does not look like a handle to drag.
constexpr double kDotLine = 1.2;
constexpr double kDotLineEdge = 2.6;

// An arrow kept clear of its origin (Manipulator::clearOfOrigin,
// mitcad#2481, mitcad#2508): how far beyond the origin its knob is drawn at
// zero, in pixels: more than a click's reach, and past each arrow it is
// drawn past (clearPast) by that and an arrow's length.
double clearLift(const Manipulator& m) {
  const HandleSize size = sizeOf(m);
  const double clear = 2.0 * size.grab + 10.0;
  return clear + std::max(m.clearPast, 0) * (clear + size.arrow);
}

// An arrow's or a ring's color while neither hovered nor dragged: its
// role's (Manipulator::color; Free Move's by its axis, mitcad#1581).
QColor handleColor(const Manipulator& manipulator) {
  return manipulator.color == ColorRole::Handle ? kHandleColor : viewColor(manipulator.color, false);
}

// The role of a handle hovered or dragged: the selection's blue, or for an
// axis-colored one (Free Move's) HandleActive, none of the axis colors
// (mitcad#1707); a pick target's the hover's, as the selection's is the
// chosen one's (mitcad#7752).
ColorRole activeRole(const Manipulator& manipulator) {
  if (isTarget(manipulator)) {
    return ColorRole::Hover;
  }
  const bool axis = manipulator.color == ColorRole::AxisX || manipulator.color == ColorRole::AxisY ||
                    manipulator.color == ColorRole::AxisZ;
  return axis ? ColorRole::HandleActive : ColorRole::Select;
}

QColor activeColor(const Manipulator& manipulator) {
  const ColorRole role = activeRole(manipulator);
  return role == ColorRole::Select ? kActiveColor : viewColor(role, false);
}

// A stroke drawn over its halo (mitcad#1581).
template <typename Draw> void haloed(QPainter& painter, const QPen& pen, Draw draw) {
  QPen halo(pen);
  halo.setColor(kHalo);
  halo.setStyle(Qt::SolidLine);
  halo.setWidthF(pen.widthF() + kHaloExtra);
  painter.setPen(halo);
  draw();
  painter.setPen(pen);
  draw();
}

constexpr double kSwatchStrip = 4.0; // the width of a pick's marker's strip, markerLabel

// A marker's label right of its point, `strip` wider for a swatch.
QRectF markerLabelRect(const QFontMetrics& font, const QPointF& at, const QString& text, double strip) {
  const QRectF label = QRectF(font.boundingRect(text)).adjusted(-5, -3, 5 + strip, 3);
  return {at + QPointF(15, -label.height() / 2), label.size()};
}

// The label drawn: the ink on a near-white box; with a valid `swatch`, a
// pick's marker's (mitcad#3467), a strip of its input's colour at the box's
// left, as the panel's swatch beside the input.
void markerLabel(QPainter& painter, const QPointF& at, const QString& text, const QColor& swatch) {
  const double strip = swatch.isValid() ? kSwatchStrip : 0.0;
  const QRectF box = markerLabelRect(painter.fontMetrics(), at, text, strip);
  markerLabelBox(painter, box);
  if (swatch.isValid()) {
    painter.setBrush(swatch);
    painter.drawRect(QRectF(box.topLeft(), QSizeF(strip, box.height())));
  }
  painter.setPen(kInk);
  painter.drawText(box.adjusted(strip, 0, 0, 0), Qt::AlignCenter, text);
}

// A coordinate of the design for the log: 6 decimals, no "-0".
QString worldNumber(double value) { return QString::number(std::abs(value) < 5e-7 ? 0.0 : value, 'f', 6); }

// A handle in the hover and drag logs: its input, a plane's square by both
// its inputs ("tx+ty", mitcad#5529), a pick target by its element.
QString loggedKey(const ManipulatorOverlay::Handle& handle) {
  if (isTarget(handle.manipulator)) {
    return QStringLiteral("%1.%2").arg(handle.key).arg(handle.manipulator.element);
  }
  return handle.manipulator.kind == Manipulator::Kind::Plane
             ? QStringLiteral("%1+%2").arg(handle.key, handle.manipulator.partner)
             : handle.key;
}

QPointF unit(const QPointF& p) {
  const double n = std::hypot(p.x(), p.y());
  return n > 1e-9 ? QPointF(p.x() / n, p.y() / n) : QPointF(0, -1);
}

// Whether a handle's points are on the screen at all: a model point with
// no number (NaN) draws nothing.
bool onScreen(const QPointF& p) { return std::isfinite(p.x()) && std::isfinite(p.y()); }

// A ring's factor: radians per unit of its value (1 when unset).
double ringFactor(const Manipulator& m) { return std::abs(m.factor) > 1e-12 ? m.factor : 1.0; }

// The angle a ring's value turns its knob by (Manipulator::factor).
double ringTurn(const Manipulator& m, double value) { return (value - m.base) * ringFactor(m); }

// A value a drag gives within the handle's minimum and maximum (mitcad#693,
// mitcad#3098): the bound itself, exactly, where it goes past one.
double bounded(const Manipulator& m, double value) { return std::min(m.maximum, std::max(m.minimum, value)); }

double handleSegmentDistance(const QPointF& p, const QPointF& a, const QPointF& b) {
  const QPointF ab = b - a;
  const double length2 = QPointF::dotProduct(ab, ab);
  const double t =
      length2 > 1e-12 ? std::clamp(QPointF::dotProduct(p - a, ab) / length2, 0.0, 1.0) : 0.0;
  const QPointF d = a + ab * t - p;
  return std::hypot(d.x(), d.y());
}

} // namespace

ManipulatorOverlay::ManipulatorOverlay(OcctViewer& viewer, const QString& command)
    : QWidget(&viewer), m_viewer(viewer), m_command(command) {
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground);
  resize(viewer.size());
  show();
  m_viewerFilter.install(&viewer);
  m_targetHold.setSingleShot(true);
  m_targetHold.setInterval(kPickListHoldMs);
  connect(&m_targetHold, &QTimer::timeout, this, &ManipulatorOverlay::openTargetList);
  // Where a press takes a handle or a value box follows every frame; the
  // places for the UI tests not each frame of a navigation, which laid out
  // and drew every handle once more, but where it ended (mitcad#3481).
  connect(&viewer, &OcctViewer::viewChanged, this, [this] {
    update();
    publishBoxes();
    if (!m_viewer.isNavigating()) {
      logPlaces();
    }
    // The arrow pointed at moved from under the pointer (a zoom, a view
    // command): its tooltip and its row's highlight end (mitcad#3833). The
    // next move with no button held finds the arrow again; a moving view
    // never points one by itself.
    if (!m_pointed.isEmpty()) {
      try {
        const int arrow = arrowAt(handleAt(m_pointer), boxAt(m_pointer));
        if (arrow < 0 || m_handles[static_cast<std::size_t>(arrow)].key != m_pointed) {
          pointArrow(-1);
        }
      } catch (const std::exception&) {
        pointArrow(-1);
      }
    }
  });
  connect(&viewer, &OcctViewer::navigationFinished, this, [this] { logPlaces(); });
  // The hint keeps below the cards over the view's top, which move with
  // the window's width and the notice card, and below the view's banner
  // (mitcad#2190).
  connect(&viewer, &OcctViewer::overlayInsetsChanged, this, &ManipulatorOverlay::placeHint);
  // And in the free room between the cards over the view and the
  // orientation cube's corner (mitcad#5568), which move with them.
  connect(&viewer, &OcctViewer::coveredChanged, this, &ManipulatorOverlay::placeHint);
  connect(&viewer, &OcctViewer::coveredChanged, this, [this] {
    // The zones' names keep out of the panels too.
    if (!m_zones.empty()) {
      publishBoxes();
      logPlaces();
      update();
    }
  });
  connect(&viewer, &OcctViewer::cubeAreaChanged, this, &ManipulatorOverlay::placeHint);
  m_banner = viewer.findChild<QWidget*>(QStringLiteral("modeBanner"), Qt::FindDirectChildrenOnly);
  if (m_banner) {
    m_bannerFilter.install(m_banner);
  }
}

ManipulatorOverlay::~ManipulatorOverlay() {
  // An arrow's tooltip goes with the handles (mitcad#3833); the session
  // clears the row's highlight itself.
  if (!m_tipShown.isEmpty()) {
    QToolTip::hideText();
  }
  // The targets' list is the view's child, not the overlay's.
  if (m_targetList) {
    m_targetList->disconnect(this);
    m_targetList->dismiss();
    m_targetList->deleteLater();
  }
}

double ManipulatorOverlay::depthOf(const Handle& handle) const {
  return handle.manipulator.origin.XYZ().Dot(m_viewer.viewDirection().XYZ());
}

std::vector<int> ManipulatorOverlay::targetsAt(const QPointF& position) const {
  std::vector<int> found;
  for (std::size_t i = 0; i < m_handles.size(); ++i) {
    if (!isTarget(m_handles[i].manipulator)) {
      continue;
    }
    const Drawn drawn = draw(m_handles[i]);
    const QPointF off = position - drawn.handle;
    if (drawn.valid && std::hypot(off.x(), off.y()) < kTargetReach) {
      found.push_back(static_cast<int>(i));
    }
  }
  std::stable_sort(found.begin(), found.end(), [this](int a, int b) {
    return depthOf(m_handles[static_cast<std::size_t>(a)]) < depthOf(m_handles[static_cast<std::size_t>(b)]);
  });
  return found;
}

double ManipulatorOverlay::targetRadius() const {
  std::vector<QPointF> places;
  for (const Handle& handle : m_handles) {
    if (isTarget(handle.manipulator)) {
      if (const Drawn drawn = draw(handle); drawn.valid) {
        places.push_back(drawn.handle);
      }
    }
  }
  double radius = kTargetRadius;
  for (std::size_t i = 0; i < places.size(); ++i) {
    for (std::size_t k = i + 1; k < places.size(); ++k) {
      const QPointF apart = places[k] - places[i];
      const double distance = std::hypot(apart.x(), apart.y());
      if (distance > kSamePlace) {
        radius = std::min(radius, distance / 2.0 - 0.5);
      }
    }
  }
  return std::max(radius, kTargetRadiusLeast);
}

void ManipulatorOverlay::openTargetList() {
  if (m_pending < 0 || handlesHidden()) {
    return;
  }
  std::vector<int> found;
  try {
    found = targetsAt(m_pressAt);
  } catch (const std::exception&) {
    return; // degenerate: the release clicks as before
  }
  if (found.size() < 2) {
    return;
  }
  // The press is the list's now: its release clicks nothing.
  m_pending = -1;
  m_targetPress = true;
  QStringList rows;
  QStringList logged;
  m_targetRows.clear();
  m_targetRow = -1;
  for (const int index : found) {
    const Handle& handle = m_handles[static_cast<std::size_t>(index)];
    rows << handle.manipulator.target;
    logged << QStringLiteral("%1 %2 [%3]").arg(m_command, loggedKey(handle), handle.manipulator.target);
    m_targetRows.emplace_back(handle.key, handle.manipulator.element);
  }
  if (!m_targetList) {
    m_targetList = new PickList(&m_viewer);
    connect(m_targetList, &PickList::rowHovered, this, [this](int row) {
      m_targetRow = row;
      if (row >= 0 && row < static_cast<int>(m_targetRows.size())) {
        const auto& [key, element] = m_targetRows[static_cast<std::size_t>(row)];
        qDebug().noquote() << QStringLiteral("Pick list hover %1 %2.%3").arg(m_command, key).arg(element);
      }
      update();
    });
    connect(m_targetList, &PickList::rowChosen, this, [this](int row, Qt::KeyboardModifiers modifiers) {
      if (row < 0 || row >= static_cast<int>(m_targetRows.size())) {
        return;
      }
      const auto [key, element] = m_targetRows[static_cast<std::size_t>(row)];
      closeTargetList(QStringLiteral("chosen"));
      qDebug().noquote() << QStringLiteral("Pick list chose %1 %2.%3").arg(m_command, key).arg(element);
      emit toggled(key, element, modifiers);
    });
    connect(m_targetList, &PickList::dismissed, this, &ManipulatorOverlay::closeTargetList);
  }
  QToolTip::hideText();
  m_targetList->open(rows, m_pressAt.toPoint(), m_viewer.rect().marginsRemoved(m_viewer.overlayInsets()),
                     m_viewer.coveredRects());
  const QPoint at = m_viewer.mapTo(m_viewer.window(), m_pressAt.toPoint());
  // As the view's own pick list logs its places and rows.
  qDebug().noquote() << QStringLiteral("Pick list at %1,%2: %3 items: %4")
                            .arg(at.x())
                            .arg(at.y())
                            .arg(rows.size())
                            .arg(logged.join(QStringLiteral("; ")));
  // Where a click takes each row, for UI tests.
  for (int row = 0; row < m_targetList->rowCount(); ++row) {
    const QRect place = m_targetList->rowRect(row);
    if (place.isEmpty()) {
      continue; // scrolled out of sight
    }
    const QPoint middle = m_targetList->mapTo(m_viewer.window(), place.center());
    qDebug().noquote() << QStringLiteral("Pick list row %1 %2 at %3,%4")
                              .arg(row + 1)
                              .arg(logged.at(row))
                              .arg(middle.x())
                              .arg(middle.y());
  }
}

void ManipulatorOverlay::closeTargetList(const QString& why) {
  m_targetHold.stop();
  if (m_targetRows.empty()) {
    return;
  }
  m_targetRows.clear();
  m_targetRow = -1;
  if (m_targetList) {
    m_targetList->dismiss();
  }
  update();
  qDebug().noquote() << QStringLiteral("Pick list closed: %1").arg(logname::text(why));
}

void ManipulatorOverlay::hideEvent(QHideEvent* event) {
  closeTargetList(QStringLiteral("the points are hidden"));
  // Hidden with the preview (Ctrl held, a set-aside command) or ended: no
  // arrow stays pointed at (mitcad#3833).
  m_pointerIn = false;
  pointArrow(-1);
  showNameCursor();
  QWidget::hideEvent(event);
}

std::vector<ManipulatorOverlay::ZoneName> ManipulatorOverlay::zoneNames() const {
  std::vector<ZoneName> names;
  if (m_held) {
    return names;
  }
  const QFontMetricsF metrics(fontMetrics());
  for (const ViewZone& zone : m_zones) {
    if (zone.label.isEmpty() || zone.points.empty()) {
      continue;
    }
    ZoneName name;
    name.key = zone.key;
    name.text = zone.label;
    name.color = viewColor(zone.role, false);
    name.point = zone.points.front();
    name.corner = m_viewer.toWidgetF(name.point);
    for (const gp_Pnt& point : zone.points) {
      const QPointF at = m_viewer.toWidgetF(point);
      if (at.x() > name.corner.x() || (at.x() == name.corner.x() && at.y() > name.corner.y())) {
        name.corner = at;
        name.point = point;
      }
    }
    if (!onScreen(name.corner)) {
      continue;
    }
    name.held =
        !zone.key.isEmpty() && std::any_of(m_handles.begin(), m_handles.end(), [this, &zone](const Handle& handle) {
          return handle.manipulator.byName && handle.key == zone.key && nameDrags(handle.manipulator);
        });
    const QSizeF size(std::ceil(metrics.horizontalAdvance(name.text)) + 10.0 + kNameStrip +
                          (name.held ? kNameGrip : 0.0),
                      metrics.height() + (name.held ? 8.0 : 6.0));
    name.box = QRectF(name.corner + QPointF(kNameGap, -size.height() / 2.0), size);
    names.push_back(name);
  }
  // From the top down, each clear of the one above; planes at one height in
  // the order given.
  std::stable_sort(names.begin(), names.end(),
                   [](const ZoneName& a, const ZoneName& b) { return a.corner.y() < b.corner.y() - 0.01; });
  const QMargins inset = m_viewer.overlayInsets();
  const QRectF room = QRectF(rect()).adjusted(4, inset.top() + 4, -4, -inset.bottom() - 4);
  double above = room.top();
  for (ZoneName& name : names) {
    name.box.moveTop(std::max(name.box.top(), above));
    above = name.box.bottom() + kNameSpace;
  }
  // Up again from the view's bottom edge.
  double below = room.bottom();
  for (auto name = names.rbegin(); name != names.rend(); ++name) {
    name->box.moveBottom(std::min(name->box.bottom(), below));
    below = name->box.top() - kNameSpace;
  }
  // In from the view's edge and the panels over it: a name under one could
  // not be taken.
  const std::vector<QRect> covered = m_viewer.coveredRects();
  for (ZoneName& name : names) {
    name.box.moveLeft(std::clamp(name.box.left(), room.left(), std::max(room.left(), room.right() - name.box.width())));
    for (std::size_t round = 0; round <= covered.size(); ++round) {
      const auto over = std::find_if(covered.begin(), covered.end(), [&name](const QRect& card) {
        return QRectF(card).adjusted(-4, -4, 4, 4).intersects(name.box);
      });
      if (over == covered.end()) {
        break;
      }
      const double left = over->left() - 5.0 - name.box.width();
      if (left < room.left()) {
        break;
      }
      name.box.moveLeft(left);
    }
  }
  return names;
}

void ManipulatorOverlay::drawZoneNames(QPainter& painter) const {
  const int at = m_drag >= 0 ? m_drag : m_pending >= 0 ? m_pending : m_hover;
  const QString active = at >= 0 && m_handles[static_cast<std::size_t>(at)].manipulator.byName
                             ? m_handles[static_cast<std::size_t>(at)].key
                             : QString();
  const std::vector<ZoneName> names = zoneNames();
  // Each tied to its plane by a line, under all the names.
  for (const ZoneName& name : names) {
    painter.setPen(QPen(name.color, 1.0));
    painter.drawLine(name.corner, QPointF(name.box.left(), name.box.center().y()));
  }
  for (const ZoneName& name : names) {
    const bool lit = name.held && name.key == active;
    markerLabelBox(painter, name.box);
    if (name.held) {
      painter.setPen(QPen(name.color, lit ? 2.0 : 1.0));
      painter.setBrush(lit ? QBrush(Qt::white) : QBrush(Qt::NoBrush));
      painter.drawRoundedRect(name.box, 3, 3);
    }
    painter.setPen(Qt::NoPen);
    painter.setBrush(name.color);
    painter.drawRect(QRectF(name.box.topLeft(), QSizeF(kNameStrip, name.box.height())));
    double left = kNameStrip;
    if (name.held) {
      // An arrow up and one down: it drags.
      const QPointF middle(name.box.left() + left + 1.0 + kNameGrip / 2.0, name.box.center().y());
      for (const double way : {-1.0, 1.0}) {
        painter.drawPolygon(QPolygonF{{middle + QPointF(-3.5, 1.5 * way), middle + QPointF(3.5, 1.5 * way),
                                       middle + QPointF(0.0, 6.5 * way)}});
      }
      left += kNameGrip;
    }
    painter.setPen(kInk);
    painter.drawText(name.box.adjusted(left, 0, 0, 0), Qt::AlignCenter, name.text);
  }
}

gp_Pnt ManipulatorOverlay::startOf(const Handle& handle) const {
  const Manipulator& m = handle.manipulator;
  if (!m.byName) {
    return m.origin;
  }
  if (m_drag >= 0 && m_nameStart) {
    return *m_nameStart;
  }
  for (const ZoneName& name : zoneNames()) {
    if (name.key == handle.key) {
      const gp_Vec along(m.direction);
      return name.point.Translated(along * -gp_Vec(m.origin, name.point).Dot(along));
    }
  }
  return m.origin;
}

void ManipulatorOverlay::showNameCursor() {
  const int at = m_drag >= 0 ? m_drag : m_hover;
  const bool on = !handlesHidden() && at >= 0 && static_cast<std::size_t>(at) < m_handles.size() &&
                  m_handles[static_cast<std::size_t>(at)].manipulator.byName &&
                  nameDrags(m_handles[static_cast<std::size_t>(at)].manipulator);
  if (on != m_nameCursor) {
    m_nameCursor = on;
    m_viewer.setDragCursor(on);
  }
}

void ManipulatorOverlay::layoutBoxes() {
  // Each value box where its handle puts it, then pushed off the boxes
  // placed before it and out of the panels floating over the view
  // (mitcad#656). A box of a value that is 0 shows only while its handle
  // or the box is under the mouse (Manipulator::boxAtZero).
  m_boxes.assign(m_handles.size(), QRectF());
  m_boxesOverMarks.assign(m_handles.size(), false);
  const std::vector<QRect> covered = m_viewer.coveredRects();
  const QRectF area = QRectF(rect()).adjusted(2, 2, -2, -2);
  std::vector<QRectF> placed;
  // The numbered dots and the picks' markers with their labels stay where
  // they are, the boxes keep off them (mitcad#7196: a value over a wing
  // section's number, over its tip's end point). Not the marker of what a
  // click would take: it follows the pointer, and a box that made way for it
  // would flee the click.
  for (const Handle& handle : m_handles) {
    const Manipulator& m = handle.manipulator;
    const bool pick = m.kind == Manipulator::Kind::Marker && handle.tint.isValid() && !handle.provisional;
    if (!pick && !isNumberedDot(m)) {
      continue;
    }
    try {
      if (const Drawn drawn = draw(handle); drawn.valid) {
        const double radius = pick ? kPickDotRadius : numberedDotRadius(fontMetrics(), m.text);
        QRectF kept(drawn.handle - QPointF(radius, radius), QSizeF(2.0 * radius, 2.0 * radius));
        if (pick && m.text.isEmpty()) {
          kept |= markerLabelRect(fontMetrics(), drawn.handle, handle.label, kSwatchStrip);
        }
        placed.push_back(kept);
      }
    } catch (const std::exception&) {
      continue; // degenerate: not drawn
    }
  }
  const std::size_t marks = placed.size();
  for (std::size_t i = 0; i < m_handles.size(); ++i) {
    const Handle& handle = m_handles[i];
    if (!handle.manipulator.valueBox && !handle.manipulator.measuredTo) {
      continue;
    }
    const int index = static_cast<int>(i);
    // A quiet handle's box (mitcad#1747) likewise, whatever its value.
    if ((handle.manipulator.quiet || (!handle.manipulator.boxAtZero && std::abs(handle.value) < 1e-12)) &&
        !isActive(index)) {
      continue;
    }
    Handle shown = handle;
    if (index == m_drag && m_visualValue) {
      shown.value = *m_visualValue;
    }
    QRectF box;
    try {
      const Drawn drawn = draw(shown);
      if (!drawn.valid) {
        continue;
      }
      box = drawn.box;
    } catch (const std::exception&) {
      continue; // degenerate: not drawn
    }
    if (box.isEmpty()) {
      continue;
    }
    const QRectF start = box;
    for (int round = 0; round < 12; ++round) {
      bool moved = false;
      for (const QRectF& other : placed) {
        const QRectF overlap = box.intersected(other.adjusted(-3, -3, 3, 3));
        if (overlap.isEmpty()) {
          continue;
        }
        // Apart along the smaller overlap, away from the other's middle.
        if (overlap.height() <= overlap.width()) {
          box.translate(0, box.center().y() >= other.center().y() ? overlap.height() : -overlap.height());
        } else {
          box.translate(box.center().x() >= other.center().x() ? overlap.width() : -overlap.width(), 0);
        }
        moved = true;
      }
      for (const QRect& card : covered) {
        const QRectF panel = QRectF(card).adjusted(-4, -4, 4, 4);
        if (!panel.intersects(box)) {
          continue;
        }
        // Out by the shortest way that stays in the view.
        const double left = box.right() - panel.left();
        const double right = panel.right() - box.left();
        const double up = box.bottom() - panel.top();
        const double down = panel.bottom() - box.top();
        std::vector<std::pair<double, QPointF>> ways{{left, QPointF(-left, 0)}, {right, QPointF(right, 0)},
                                                     {up, QPointF(0, -up)}, {down, QPointF(0, down)}};
        std::sort(ways.begin(), ways.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
        for (const auto& way : ways) {
          if (area.contains(box.translated(way.second))) {
            box.translate(way.second);
            break;
          }
        }
        moved = true;
      }
      if (!moved) {
        break;
      }
    }
    // Still on another, squeezed between one over it and one under it
    // (mitcad#7196: two sections' dots): beside them, where there is room.
    std::vector<QRectF> taken;
    for (const QRectF& other : placed) {
      taken.push_back(other.adjusted(-3, -3, 3, 3));
    }
    for (const QRect& card : covered) {
      taken.push_back(QRectF(card).adjusted(-4, -4, 4, 4));
    }
    const QRectF inner = box.adjusted(0.01, 0.01, -0.01, -0.01); // side by side is not on it
    if (std::any_of(taken.begin(), taken.end(), [&inner](const QRectF& other) { return other.intersects(inner); })) {
      box = clearBeside(start, taken, area).value_or(box);
    }
    m_boxesOverMarks[i] =
        std::any_of(placed.begin(), placed.begin() + static_cast<std::ptrdiff_t>(marks),
                    [&box](const QRectF& mark) { return mark.intersects(box); });
    placed.push_back(box);
    m_boxes[i] = box;
  }
}

void ManipulatorOverlay::publishBoxes() {
  // Where a click edits a value: the view offers no picks there.
  layoutBoxes();
  std::vector<QRect> boxes;
  for (std::size_t i = 0; i < m_boxes.size() && i < m_handles.size(); ++i) {
    // None while hidden with the preview (mitcad#1421); a size to read only
    // takes no click (mitcad#7307).
    if (!m_boxes[i].isEmpty() && !handlesHidden() && !m_handles[i].manipulator.measuredTo) {
      boxes.push_back(m_boxes[i].toAlignedRect());
    }
  }
  m_viewer.setHandleBoxes(boxes);
  // Nor where a press stays with a handle (mitcad#1105), as handleAt()
  // measures: within its reach (sizeOf) of an arrow, of a ring or of a
  // knob's edge. None once hidden (the command ended; deleted later).
  std::vector<OcctViewer::HandleArea> areas;
  for (const Handle& handle : m_handles) {
    if (handlesHidden()) {
      break;
    }
    if (handle.manipulator.kind == Manipulator::Kind::Marker) {
      continue;
    }
    if ((handle.manipulator.kind == Manipulator::Kind::Arrow || handle.manipulator.kind == Manipulator::Kind::Plane) &&
        seenEdgeOn(handle.manipulator)) {
      continue; // a large arrow seen end-on, a plane seen edge-on: no press (mitcad#1707, mitcad#5529)
    }
    Drawn drawn;
    try {
      drawn = draw(handle);
    } catch (const std::exception&) {
      continue; // degenerate: not drawn, takes nothing
    }
    if (!drawn.valid) {
      continue;
    }
    const HandleSize size = sizeOf(handle.manipulator);
    if (handle.manipulator.kind == Manipulator::Kind::Plane && drawn.ring.size() == 5) {
      // A plane's square (mitcad#5529), filled by lines across it from
      // one side to the other, each reaching halfway to the next, and its
      // outline's reach.
      const QPointF a = drawn.ring[0];
      const QPointF b = drawn.ring[1];
      const QPointF across = drawn.ring[3] - a;
      const double gap = std::hypot(across.x(), across.y()) / 4.0;
      for (int k = 0; k <= 4; ++k) {
        OcctViewer::HandleArea line;
        line.line << a + across * (k / 4.0) << b + across * (k / 4.0);
        line.reach = std::max(gap / 2.0 + 1.0, planeSizeOf(handle.manipulator).reach);
        areas.push_back(line);
      }
      continue;
    }
    OcctViewer::HandleArea knob;
    knob.line.append(drawn.handle);
    if (handle.manipulator.kind == Manipulator::Kind::Toggle) {
      knob.reach = isTarget(handle.manipulator) ? kTargetReach : kToggleReach;
      if (drawn.tip != drawn.handle) {
        knob.line.append(drawn.tip); // a pointing toggle's whole arrow
        knob.reach = kTogglePointerReach;
      }
      areas.push_back(knob);
    } else if (handle.manipulator.byName) {
      const double half = drawn.name.height() / 2.0; // the whole name
      knob.line = QPolygonF{{QPointF(drawn.name.left() + half, drawn.handle.y()),
                             QPointF(drawn.name.right() - half, drawn.handle.y())}};
      knob.reach = half + 1.0;
      areas.push_back(knob);
    } else if (handle.manipulator.kind == Manipulator::Kind::Arrow) {
      knob.line.append(drawn.tip); // the whole arrow
      knob.reach = arrowReach(handle.manipulator);
      areas.push_back(knob);
    } else {
      knob.reach = size.grab + size.knob / 2.0; // a ring's knob
      areas.push_back(knob);
      if (drawn.ring.size() > 1) {
        OcctViewer::HandleArea ring;
        ring.line = drawn.ring;
        ring.reach = size.grab;
        areas.push_back(ring);
      }
    }
  }
  m_viewer.setHandleAreas(this, std::move(areas));
}

QStringList ManipulatorOverlay::boxKeys() const {
  QStringList keys;
  for (std::size_t i = 0; i < m_handles.size() && i < m_boxes.size(); ++i) {
    if (m_handles[i].manipulator.valueBox) {
      keys << m_handles[i].key;
    }
  }
  return keys;
}

std::optional<QPoint> ManipulatorOverlay::boxCentre(const QString& key) const {
  for (std::size_t i = 0; i < m_handles.size() && i < m_boxes.size(); ++i) {
    if (m_handles[i].key != key) {
      continue;
    }
    if (!m_boxes[i].isEmpty()) {
      return m_boxes[i].center().toPoint();
    }
    // A box hidden at 0: where its handle is.
    try {
      const Drawn drawn = draw(m_handles[i]);
      if (drawn.valid) {
        return drawn.handle.toPoint();
      }
    } catch (const std::exception&) {
    }
  }
  return std::nullopt;
}

std::optional<ManipulatorOverlay::EditorAnchor> ManipulatorOverlay::editorAnchor(const QString& key) const {
  if (!isVisible() || m_held) {
    return std::nullopt; // hidden with the preview (Ctrl held), or set aside
  }
  for (std::size_t i = 0; i < m_handles.size(); ++i) {
    const Handle& handle = m_handles[i];
    if (handle.key != key ||
        (handle.manipulator.kind != Manipulator::Kind::Arrow && handle.manipulator.kind != Manipulator::Kind::Ring)) {
      continue;
    }
    if (i < m_boxes.size() && !m_boxes[i].isEmpty()) {
      return EditorAnchor{m_boxes[i].center().toPoint(), true};
    }
    // The handle dragged where it is drawn, following the pointer (an
    // editor kept open through the drag, mitcad#4638).
    Handle shown = handle;
    if (static_cast<int>(i) == m_drag && m_visualValue) {
      shown.value = *m_visualValue;
    }
    try {
      if (const Drawn drawn = draw(shown); drawn.valid && rect().contains(drawn.handle.toPoint())) {
        return EditorAnchor{drawn.handle.toPoint(), false};
      }
    } catch (const std::exception&) {
      // Degenerate: not drawn.
    }
  }
  return std::nullopt;
}

QRect ManipulatorOverlay::editorPlace(const QPoint& knob, const QSize& size, bool overBox) const {
  // The view's area less a margin; a view smaller than the editor keeps
  // it at its top left corner.
  const QRectF area = QRectF(rect()).adjusted(2, 2, -2, -2);
  const auto inside = [&area](QRectF box) {
    box.moveLeft(std::clamp(box.left(), area.left(), std::max(area.left(), area.right() - box.width())));
    box.moveTop(std::clamp(box.top(), area.top(), std::max(area.top(), area.bottom() - box.height())));
    return box;
  };
  const std::vector<QRect> covered = m_viewer.coveredRects();
  const auto clear = [&covered](const QRectF& box) {
    return std::none_of(covered.begin(), covered.end(),
                        [&box](const QRect& card) { return QRectF(card).adjusted(-4, -4, 4, 4).intersects(box); });
  };
  QRectF box(QPointF(0, 0), QSizeF(size));
  std::vector<QRectF> tries;
  if (overBox) {
    box.moveCenter(knob);
    tries.push_back(box);
  } else {
    // Above the knob, then below it, then to its sides: a knob's reach
    // (about 12 px) clear of it, so that it stays to be dragged.
    const double gap = 14.0;
    box.moveCenter(QPointF(knob.x(), knob.y() - gap - size.height() / 2.0));
    tries.push_back(box);
    box.moveCenter(QPointF(knob.x(), knob.y() + gap + size.height() / 2.0));
    tries.push_back(box);
    box.moveCenter(QPointF(knob.x() + gap + size.width() / 2.0, knob.y()));
    tries.push_back(box);
    box.moveCenter(QPointF(knob.x() - gap - size.width() / 2.0, knob.y()));
    tries.push_back(box);
  }
  // The first place that is clear of the panels and the value boxes shown
  // (the readouts stay readable), kept inside the view.
  for (const QRectF& each : tries) {
    const QRectF placed = inside(each);
    const bool offBoxes = std::none_of(m_boxes.begin(), m_boxes.end(), [&placed](const QRectF& shown) {
      return !shown.isEmpty() && shown.adjusted(-3, -3, 3, 3).intersects(placed);
    });
    if (clear(placed) && (overBox || offBoxes)) {
      return placed.toAlignedRect();
    }
  }
  // Otherwise the first place pushed out of the panels by the shortest way
  // that stays in the view (as layoutBoxes moves a value box).
  box = inside(tries.front());
  for (int round = 0; round < 8 && !clear(box); ++round) {
    for (const QRect& card : covered) {
      const QRectF panel = QRectF(card).adjusted(-4, -4, 4, 4);
      if (!panel.intersects(box)) {
        continue;
      }
      const double left = box.right() - panel.left();
      const double right = panel.right() - box.left();
      const double up = box.bottom() - panel.top();
      const double down = panel.bottom() - box.top();
      std::vector<std::pair<double, QPointF>> ways{{left, QPointF(-left, 0)}, {right, QPointF(right, 0)},
                                                   {up, QPointF(0, -up)}, {down, QPointF(0, down)}};
      std::sort(ways.begin(), ways.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
      for (const auto& way : ways) {
        if (area.contains(box.translated(way.second))) {
          box.translate(way.second);
          break;
        }
      }
    }
  }
  return inside(box).toAlignedRect();
}

QString ManipulatorOverlay::editorPlaceNote(const QRect& placed, const QString& key) const {
  const bool inView = rect().contains(placed);
  const std::vector<QRect> covered = m_viewer.coveredRects();
  const bool offPanels = std::none_of(covered.begin(), covered.end(),
                                      [&placed](const QRect& card) { return card.intersects(placed); });
  bool offBoxes = true;
  for (std::size_t i = 0; i < m_boxes.size() && i < m_handles.size(); ++i) {
    if (m_handles[i].key != key && !m_boxes[i].isEmpty() && m_boxes[i].intersects(QRectF(placed))) {
      offBoxes = false;
    }
  }
  return QStringLiteral("%1, %2, %3")
      .arg(inView ? QStringLiteral("inside the 3D View") : QStringLiteral("outside the 3D View"),
           offPanels ? QStringLiteral("clear of the panels over it") : QStringLiteral("over a panel"),
           offBoxes ? QStringLiteral("clear of the value boxes") : QStringLiteral("over a value box"));
}

void ManipulatorOverlay::setEditorKey(const QString& key) {
  if (key == m_editorKey) {
    return;
  }
  m_editorKey = key;
  update(); // the drag's own box goes or comes
}

QString ManipulatorOverlay::pressedValueKey(const QPointF& position) const {
  if (handlesHidden() || boxAt(position) >= 0) {
    return {};
  }
  const int at = handleAt(position);
  if (at < 0) {
    return {};
  }
  const Handle& handle = m_handles[static_cast<std::size_t>(at)];
  const bool value =
      handle.manipulator.kind == Manipulator::Kind::Arrow || handle.manipulator.kind == Manipulator::Kind::Ring;
  return value ? handle.key : QString();
}

QRectF ManipulatorOverlay::dragBoxRect() const {
  if (m_drag < 0 || static_cast<std::size_t>(m_drag) >= m_handles.size()) {
    return {};
  }
  const Handle& handle = m_handles[static_cast<std::size_t>(m_drag)];
  if (!handle.dragBox || handle.manipulator.valueBox || handle.manipulator.byName || handle.text.isEmpty() ||
      (!m_editorKey.isEmpty() && handle.key == m_editorKey)) {
    return {};
  }
  Handle shown = handle;
  if (m_visualValue) {
    shown.value = *m_visualValue;
  }
  const Drawn drawn = draw(shown);
  if (!drawn.valid) {
    return {};
  }
  // As large as its text, as the value boxes are (draw), where the value
  // editor would open at the knob: above it, else below or beside it, off
  // the panels and the value boxes, inside the view.
  const QRectF text = fontMetrics().boundingRect(handle.text);
  const QSize size(static_cast<int>(std::ceil(text.width() + 12.0)), static_cast<int>(std::ceil(text.height() + 6.0)));
  return QRectF(editorPlace(drawn.handle.toPoint(), size, false));
}

void ManipulatorOverlay::logDragBox() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_drag < 0 || !isVisible() || m_held) {
    return;
  }
  QRectF box;
  try {
    box = dragBoxRect();
  } catch (const std::exception&) {
    return; // degenerate: not drawn
  }
  if (box.isEmpty()) {
    return;
  }
  const QString text = m_handles[static_cast<std::size_t>(m_drag)].text;
  if (text == m_dragBoxLogged) {
    return;
  }
  m_dragBoxLogged = text;
  const QPoint centre = mapTo(window(), box.center().toPoint());
  qDebug().noquote() << QStringLiteral("Drag value box %1 %2: %3 at %4,%5")
                            .arg(m_command, m_handles[static_cast<std::size_t>(m_drag)].key, text)
                            .arg(centre.x())
                            .arg(centre.y());
}

void ManipulatorOverlay::setLines(std::vector<std::vector<gp_Pnt>> lines) {
  if (lines.size() != m_lines.size()) {
    // For UI tests: the command's own lines (a belt's pitch line) came or went.
    qDebug().noquote() << QStringLiteral("Lines %1: %2").arg(m_command).arg(static_cast<qlonglong>(lines.size()));
  }
  m_lines = std::move(lines);
  update();
}

void ManipulatorOverlay::setZones(std::vector<ViewZone> zones) {
  if (zones == m_zones) {
    return; // the pointer moved within the same cell: nothing to draw again
  }
  m_zones = std::move(zones);
  update();
  // The names that are handles moved with them.
  if (std::any_of(m_handles.begin(), m_handles.end(), [](const Handle& handle) { return handle.manipulator.byName; })) {
    publishBoxes();
    if (m_drag < 0) {
      logPlaces();
    }
  }
}

void ManipulatorOverlay::setHandles(std::vector<Handle> handles) {
  const auto retained = [&](int index) {
    if (index < 0) { return -1; }
    const Handle& previous = m_handles[static_cast<std::size_t>(index)];
    for (std::size_t i = 0; i < handles.size(); ++i) {
      const Handle& next = handles[i];
      const Manipulator& a = previous.manipulator;
      const Manipulator& b = next.manipulator;
      // One of an input's several handles (InputDef::manipulators,
      // mitcad#1747) is named by its element: it keeps its drag where the
      // drag's other inputs move it a little (an image's corner, whose
      // opposite corner stays up to the panel's rounding of its centre).
      const bool named = a.kind != Manipulator::Kind::Toggle && a.element >= 0;
      const bool samePlace =
          named || (a.origin.IsEqual(b.origin, 1e-9) && a.direction.IsEqual(b.direction, 1e-12) &&
                    ((a.kind != Manipulator::Kind::Ring && a.kind != Manipulator::Kind::Plane) ||
                     a.reference.IsEqual(b.reference, 1e-12)) &&
                    (a.kind != Manipulator::Kind::Arrow || (a.base == b.base && a.factor == b.factor)));
      if (next.key == previous.key && a.kind == b.kind && a.element == b.element && samePlace &&
          std::isfinite(next.value)) {
        return static_cast<int>(i);
      }
    }
    return -1;
  };
  // The targets' list goes with a target it lists.
  if (std::any_of(m_targetRows.begin(), m_targetRows.end(), [&handles](const std::pair<QString, int>& row) {
        return std::none_of(handles.begin(), handles.end(), [&row](const Handle& handle) {
          return isTarget(handle.manipulator) && handle.key == row.first && handle.manipulator.element == row.second;
        });
      })) {
    closeTargetList(QStringLiteral("a listed point is gone"));
  }
  // A normal form refresh retains the local pointer feedback. A changed
  // placement/kind, or a removed handle, invalidates its grab geometry.
  const int held = m_drag >= 0 ? m_drag : m_pending;
  m_drag = retained(m_drag);
  m_pending = retained(m_pending);
  if (held >= 0 && m_drag < 0 && m_pending < 0) {
    // Its release then says nothing: why, for a UI test's log.
    const Handle& lost = m_handles[static_cast<std::size_t>(held)];
    const auto placeOf = [](const Manipulator& m) {
      return QStringLiteral("%1,%2,%3 along %4,%5,%6")
          .arg(worldNumber(m.origin.X()), worldNumber(m.origin.Y()), worldNumber(m.origin.Z()),
               worldNumber(m.direction.X()), worldNumber(m.direction.Y()), worldNumber(m.direction.Z()));
    };
    const auto next = std::find_if(handles.begin(), handles.end(), [&lost](const Handle& handle) {
      return handle.key == lost.key && handle.manipulator.kind == lost.manipulator.kind &&
             handle.manipulator.element == lost.manipulator.element;
    });
    qDebug().noquote() << QStringLiteral("Handle let go %1 %2 at %3: %4")
                              .arg(m_command, loggedKey(lost))
                              .arg(lost.value, 0, 'g', 10)
                              .arg(next == handles.end()
                                       ? QStringLiteral("the command shows it no more")
                                       : QStringLiteral("it was at %1, is at %2")
                                             .arg(placeOf(lost.manipulator), placeOf(next->manipulator)));
  }
  if (m_drag < 0) {
    m_visualValue.reset();
  }
  // A zone's name under the pointer stays lit through a refresh.
  const bool named = m_hover >= 0 && m_handles[static_cast<std::size_t>(m_hover)].manipulator.byName;
  const int hover = named ? retained(m_hover) : -1;
  m_handles = std::move(handles);
  m_hover = hover;
  m_boxHover = -1;
  update();
  showNameCursor();
  publishBoxes();
  logPlaces();
  logDragBox(); // the dragged value's new text (mitcad#4638)
  // The arrow pointed at keeps its tooltip and its row's highlight where
  // the handles made again (a preview's refresh) still have it under the
  // pointer, with its field's label as it is now; else they end
  // (mitcad#3833).
  try {
    const bool looked = m_pointerIn && m_drag < 0 && m_pending < 0 && !handlesHidden();
    pointArrow(looked ? arrowAt(handleAt(m_pointer), boxAt(m_pointer)) : -1);
  } catch (const std::exception&) {
    pointArrow(-1); // a handle that cannot be worked out takes no hover
  }
}

void ManipulatorOverlay::setHint(const QString& text) {
  if (text == m_hint) {
    return;
  }
  m_hint = text;
  qDebug().noquote() << (text.isEmpty() ? QStringLiteral("View hint %1 cleared").arg(m_command)
                                        : QStringLiteral("View hint %1: %2").arg(m_command, text));
  placeHint();
}

QRectF ManipulatorOverlay::hintRect() const {
  if (m_hint.isEmpty()) {
    return {};
  }
  // Its whole text on one line, a little room to spare so that the
  // painter's rounding wraps no word (mitcad#5568).
  const QFontMetricsF metrics(font());
  const QSizeF pill(std::ceil(metrics.horizontalAdvance(m_hint)) + 2.0 * kHintPadding + 2.0,
                    metrics.height() + 14.0);
  const auto heightFor = [this, &metrics](double width) {
    const QRectF room(0.0, 0.0, std::max(1.0, width - 2.0 * kHintPadding), 1e6);
    return metrics.boundingRect(room, Qt::AlignHCenter | Qt::TextWordWrap, m_hint).height() + 14.0;
  };
  const QRectF banner = m_banner && m_banner->isVisible() ? QRectF(m_banner->geometry()) : QRectF();
  // In the free room between the cards over the view and the orientation
  // cube's corner with its buttons (a moved cube's too, mitcad#3347), whole
  // or wrapped, never elided (mitcad#5568).
  std::vector<QRectF> obstacles;
  for (const QRect& card : m_viewer.coveredRects()) {
    obstacles.emplace_back(card);
  }
  // A bare card's whole rectangle (the Browser's), not only where it takes
  // the mouse: its rows and header show over all of it.
  for (const QRect& card : m_viewer.cardSlots()) {
    obstacles.emplace_back(card);
  }
  for (const QRect& control : m_viewer.cubeControlRects()) {
    obstacles.emplace_back(control);
  }
  return freeViewHintRect(QSizeF(m_viewer.size()), m_viewer.overlayInsets(), banner, pill, heightFor, obstacles);
}

int ManipulatorOverlay::hintLines(const QRectF& box) const {
  const double line = QFontMetricsF(font()).lineSpacing();
  return line > 0.0 ? std::max(1, static_cast<int>(std::lround((box.height() - 14.0) / line))) : 1;
}

QRectF ManipulatorOverlay::shownHint() const { return isVisible() && !m_held ? hintRect() : QRectF(); }

void ManipulatorOverlay::placeHint() {
  update();
  const QRectF box = hintRect();
  if (box != m_hintPlaced) {
    // The view's other notices keep below it (mitcad#3054).
    m_hintPlaced = box;
    emit hintMoved();
  }
  if (box.isEmpty()) {
    m_hintLogged.clear(); // logged again when a hint shows
    return;
  }
  if (!uiPlacesLogged()) {
    return;
  }
  // Where it is in the window, for UI tests: below the cards over the
  // view's top (mitcad#2190), and on how many lines its whole text is
  // (mitcad#5568: one where the view has the room).
  const QRect rect = box.toAlignedRect();
  const QPoint at = m_viewer.mapTo(m_viewer.window(), rect.topLeft());
  const int lines = hintLines(box);
  const QString place = QStringLiteral("View hint at %1,%2 %3x%4, %5 line%6")
                            .arg(at.x())
                            .arg(at.y())
                            .arg(rect.width())
                            .arg(rect.height())
                            .arg(lines)
                            .arg(lines == 1 ? QString() : QStringLiteral("s"));
  if (place != m_hintLogged) {
    m_hintLogged = place;
    qDebug().noquote() << place;
  }
}

double ManipulatorOverlay::pixelSize(const gp_Pnt& at) const {
  const gp_Dir up = m_viewer.viewUp();
  const QPointF a = m_viewer.toWidgetF(at);
  const QPointF b = m_viewer.toWidgetF(at.Translated(gp_Vec(up)));
  const double pixels = std::hypot(b.x() - a.x(), b.y() - a.y());
  return pixels > 1e-9 ? 1.0 / pixels : 1.0;
}

double ManipulatorOverlay::ringRadius(const Manipulator& m) const {
  // Round geometry (Manipulator::radius, mitcad#1747): an arrow's length
  // and twice its reach beyond it, so that the arrows at its edge stay
  // inside the ring; else the usual size on the screen.
  const HandleSize size = sizeOf(m);
  const double pixel = pixelSize(m.origin);
  return m.radius > 0.0 ? m.radius + (size.arrow + 2.0 * size.grab) * pixel : size.ring * pixel;
}

bool ManipulatorOverlay::isActive(int index) const {
  return index == m_hover || index == m_drag || index == m_boxHover;
}

bool ManipulatorOverlay::seenEdgeOn(const Manipulator& m) const {
  // How far the handle's axis (a ring's) or direction (an arrow's) lies
  // along the view direction: a ring whose axis is nearly across it lies
  // nearly in it, an arrow nearly along it points at the viewer.
  const double along = std::abs(gp_Vec(m.direction).Dot(gp_Vec(m_viewer.viewDirection())));
  if (m.kind == Manipulator::Kind::Ring) {
    return along < kEdgeOnSine;
  }
  if (m.kind == Manipulator::Kind::Plane) {
    // Its plane's normal nearly across the view direction: the square is
    // seen as a thin sliver (mitcad#5529).
    const gp_Vec normal = gp_Vec(m.direction).Crossed(gp_Vec(m.reference));
    if (normal.Magnitude() < 1e-9) {
      return true;
    }
    return std::abs(normal.Normalized().Dot(gp_Vec(m_viewer.viewDirection()))) < kEdgeOnSine;
  }
  return m.kind == Manipulator::Kind::Arrow && m.large && along > kEdgeOnCosine;
}

bool ManipulatorOverlay::nameDrags(const Manipulator& m) const {
  return std::abs(gp_Vec(m.direction).Dot(gp_Vec(m_viewer.viewDirection()))) < kNameEndOnCosine;
}

ManipulatorOverlay::Drawn ManipulatorOverlay::draw(const Handle& handle) const {
  Drawn drawn;
  const Manipulator& m = handle.manipulator;
  if (!std::isfinite(handle.value)) {
    return drawn;
  }
  // The value box (mitcad#656) centred at a point, as large as its text.
  const auto around = [this, &handle](const QPointF& centre) {
    const QRectF text = fontMetrics().boundingRect(handle.text);
    const QSizeF size(text.width() + 12.0, text.height() + 6.0);
    return QRectF(centre - QPointF(size.width() / 2.0, size.height() / 2.0), size);
  };
  const bool boxed = m.valueBox && !handle.text.isEmpty();
  if (m.kind == Manipulator::Kind::Marker && m.measuredTo) {
    // A size to read (mitcad#7307): its line and the box at its middle.
    drawn.origin = m_viewer.toWidgetF(m.origin);
    drawn.tip = m_viewer.toWidgetF(*m.measuredTo);
    drawn.handle = (drawn.origin + drawn.tip) / 2.0;
    drawn.box = around(drawn.handle);
    drawn.valid = onScreen(drawn.origin) && onScreen(drawn.tip);
    return drawn;
  }
  if (m.kind == Manipulator::Kind::Toggle || m.kind == Manipulator::Kind::Marker) {
    drawn.origin = m_viewer.toWidgetF(m.origin);
    drawn.handle = drawn.origin;
    drawn.tip = drawn.origin;
    if (m.pointing) {
      // A short arrow the way it points on the screen; seen end-on (within
      // about 15 degrees of the view direction), none: a dot or a cross
      // where it starts (paintEvent). A pointing toggle's is longer
      // (mitcad#3018).
      const double along = gp_Vec(m.direction).Dot(gp_Vec(m_viewer.viewDirection()));
      if (std::abs(along) < kEdgeOnCosine) {
        const QPointF way = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.direction))) - drawn.origin;
        drawn.tip = drawn.origin +
                    unit(way) * (m.kind == Manipulator::Kind::Toggle ? kTogglePointerLength : kPointerLength);
      }
    } else if (m.kind == Manipulator::Kind::Toggle && m.standOff > 0.0) {
      // The dot off its origin (mitcad#7196); on it while its way is seen
      // end-on.
      const double along = gp_Vec(m.direction).Dot(gp_Vec(m_viewer.viewDirection()));
      if (std::abs(along) < kEdgeOnCosine) {
        const QPointF way = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.direction))) - drawn.origin;
        drawn.handle = drawn.origin + unit(way) * m.standOff;
        drawn.tip = drawn.handle;
      }
    }
    drawn.valid = onScreen(drawn.origin) && onScreen(drawn.handle) && onScreen(drawn.tip);
    return drawn;
  }
  if (m.kind == Manipulator::Kind::Plane) {
    // The point both values put it at (`origin`, the screen's), and the
    // square beside it in the plane, its corners in `ring` (closed), its
    // middle where a drag grabs it (mitcad#5529).
    const gp_Vec d(m.direction);
    const gp_Vec r(m.reference);
    const gp_Pnt knob = m.origin.Translated(d * ((handle.value - m.base) * m.factor) + r * (m.partnerValue * m.factor));
    const double pixel = pixelSize(knob);
    const PlaneSize size = planeSizeOf(m);
    const auto at = [&](double a, double b) { return m_viewer.toWidgetF(knob.Translated((d * a + r * b) * pixel)); };
    drawn.origin = m_viewer.toWidgetF(knob);
    drawn.ring << at(size.inner, size.inner) << at(size.outer, size.inner) << at(size.outer, size.outer)
               << at(size.inner, size.outer) << at(size.inner, size.inner);
    const double middle = (size.inner + size.outer) / 2.0;
    drawn.handle = at(middle, middle);
    drawn.tip = drawn.handle;
    drawn.valid = onScreen(drawn.origin) && onScreen(drawn.handle) &&
                  std::all_of(drawn.ring.begin(), drawn.ring.end(), [](const QPointF& p) { return onScreen(p); });
    return drawn;
  }
  if (m.byName) {
    for (const ZoneName& name : zoneNames()) {
      if (name.key == handle.key) {
        drawn.origin = name.corner;
        drawn.handle = name.box.center();
        drawn.tip = drawn.handle;
        drawn.name = name.box;
        drawn.valid = true;
        break;
      }
    }
    return drawn;
  }
  if (m.kind == Manipulator::Kind::Arrow) {
    const gp_Pnt end = m.origin.Translated(gp_Vec(m.direction) * ((handle.value - m.base) * m.factor));
    drawn.origin = m_viewer.toWidgetF(m.origin);
    drawn.handle = m_viewer.toWidgetF(end);
    const QPointF along = m_viewer.toWidgetF(end.Translated(gp_Vec(m.direction))) - drawn.handle;
    if (m.clearOfOrigin) {
      // Off what the arrow starts from (mitcad#2481), and past the arrows
      // it is drawn past (mitcad#2508): lifted along the arrow at zero,
      // less as the value's point moves away either way (clearDrawn), so
      // that a drag moves it from where it is drawn without a jump.
      const QPointF way = unit(along);
      const double ahead = QPointF::dotProduct(drawn.handle - drawn.origin, way);
      drawn.handle += way * (clearDrawn(ahead, clearLift(m)) - ahead);
    }
    drawn.tip = m.square ? drawn.handle : drawn.handle + unit(along) * sizeOf(m).arrow;
    if (boxed) {
      // A dimension's value on its line: at its middle, or, where the
      // dimension is too short on the screen to hold it, on the line
      // beyond the reference, away from the point.
      const QPointF middle = (drawn.origin + drawn.handle) / 2.0;
      const QPointF span = drawn.handle - drawn.origin;
      const double length = std::hypot(span.x(), span.y());
      const QPointF line = length > 1.0 ? unit(span) : unit(along);
      const QRectF box = around(QPointF());
      const double half = std::hypot(box.width(), box.height()) / 2.0;
      drawn.box = m.boxAtTip ? around(drawn.tip + unit(along) * (half + 12.0))
                  : length > box.width() + 24.0 ? around(middle)
                                                : around(drawn.origin - line * (half + 10.0));
    }
    drawn.valid = onScreen(drawn.origin) && onScreen(drawn.handle) && onScreen(drawn.tip);
    return drawn;
  }
  const gp_Vec cross = gp_Vec(m.direction).Crossed(gp_Vec(m.reference));
  if (cross.Magnitude() < 1e-9) {
    return drawn; // a ring without a reference across its axis
  }
  const double radius = ringRadius(m);
  const gp_Dir side(cross);
  const auto at = [&](double angle) {
    return m_viewer.toWidgetF(m.origin.Translated(
        (gp_Vec(m.reference) * std::cos(angle) + gp_Vec(side) * std::sin(angle)) * radius));
  };
  for (int i = 0; i <= 64; ++i) {
    drawn.ring << at(2.0 * kPi * i / 64.0);
  }
  drawn.origin = m_viewer.toWidgetF(m.origin);
  // The angle the value turns the knob by: the value itself, or a length
  // along an arc (Press Pull along a turn, mitcad#1850) times its factor.
  const double turned = ringTurn(m, handle.value);
  drawn.handle = at(turned);
  drawn.tip = drawn.handle;
  if (boxed) {
    // An angle's dimension (mitcad#656): its zero line along the
    // reference it is measured from, out past the ring, and the arc from
    // there to the knob; the value beyond the arc's middle.
    drawn.zero = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.reference) * radius * 1.35));
    const int steps = std::max(2, static_cast<int>(std::abs(turned) / (2.0 * kPi) * 64.0) + 2);
    for (int i = 0; i <= steps; ++i) {
      drawn.arc << at(turned * i / steps);
    }
    const QPointF arcMiddle = at(turned / 2.0);
    drawn.box = around(arcMiddle + unit(arcMiddle - drawn.origin) * 26.0);
  }
  drawn.valid = onScreen(drawn.origin) && onScreen(drawn.handle) && onScreen(drawn.tip);
  return drawn;
}

int ManipulatorOverlay::boxAt(const QPointF& position) const {
  for (std::size_t i = 0; i < m_boxes.size() && i < m_handles.size(); ++i) {
    if (!m_boxes[i].isEmpty() && !m_handles[i].manipulator.measuredTo &&
        m_boxes[i].adjusted(-2, -2, 2, 2).contains(position)) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

int ManipulatorOverlay::handleAt(const QPointF& position) const {
  // The handle the position is the most within the reach of (sizeOf: a
  // larger handle reaches further, mitcad#1581). Seen edge-on
  // (seenEdgeOn, mitcad#1707), a large arrow takes no press, and a ring
  // none within an arrow's reach: seen head-on, a ring about an axis in
  // the view's plane is drawn as a line over the arrows, which win.
  bool nearArrow = false;
  for (const Handle& handle : m_handles) {
    const Manipulator& m = handle.manipulator;
    if (m.kind != Manipulator::Kind::Arrow || m.byName || seenEdgeOn(m)) {
      continue;
    }
    const Drawn drawn = draw(handle);
    if (drawn.valid && handleSegmentDistance(position, drawn.handle, drawn.tip) < arrowReach(m)) {
      nearArrow = true;
      break;
    }
  }
  int best = -1;
  double nearest = 0.0; // how far within its reach; none outside it
  for (std::size_t i = 0; i < m_handles.size(); ++i) {
    const Manipulator& m = m_handles[i].manipulator;
    if (m.kind == Manipulator::Kind::Marker || m.kind == Manipulator::Kind::Plane) {
      continue; // annotations never intercept point selection or dragging; planes below
    }
    if ((m.kind == Manipulator::Kind::Arrow || (m.kind == Manipulator::Kind::Ring && nearArrow)) && seenEdgeOn(m)) {
      continue;
    }
    const Drawn drawn = draw(m_handles[i]);
    if (!drawn.valid) {
      continue;
    }
    if (m.byName) {
      if (drawn.name.adjusted(-1, -1, 1, 1).contains(position)) {
        return static_cast<int>(i); // drawn over the arrows
      }
      continue;
    }
    const HandleSize size = sizeOf(m);
    double beyond = 0.0; // the distance less the reach
    if (m.kind == Manipulator::Kind::Toggle && drawn.tip != drawn.handle) {
      beyond = handleSegmentDistance(position, drawn.handle, drawn.tip) - kTogglePointerReach;
    } else if (m.kind == Manipulator::Kind::Toggle) {
      const QPointF d = position - drawn.handle;
      beyond = std::hypot(d.x(), d.y()) - (isTarget(m) ? kTargetReach : kToggleReach);
    } else if (m.kind == Manipulator::Kind::Arrow) {
      beyond = handleSegmentDistance(position, drawn.handle, drawn.tip) - arrowReach(m);
    } else {
      const QPointF d = position - drawn.handle;
      double distance = std::hypot(d.x(), d.y()) - size.knob / 2.0; // the handle's knob is the easiest to grab
      for (int k = 0; k + 1 < drawn.ring.size(); ++k) {
        distance = std::min(distance, handleSegmentDistance(position, drawn.ring[k], drawn.ring[k + 1]));
      }
      beyond = distance - size.grab;
    }
    if (beyond < nearest) {
      nearest = beyond;
      best = static_cast<int>(i);
    }
  }
  if (best >= 0) {
    // Of the pick targets drawn at one place, the one drawn on top.
    if (isTarget(m_handles[static_cast<std::size_t>(best)].manipulator)) {
      const QPointF place = draw(m_handles[static_cast<std::size_t>(best)]).handle;
      for (const int index : targetsAt(position)) { // nearest to the viewer first
        const QPointF off = draw(m_handles[static_cast<std::size_t>(index)]).handle - place;
        if (std::hypot(off.x(), off.y()) <= kSamePlace) {
          return index;
        }
      }
    }
    return best;
  }
  // A plane handle (mitcad#5529) only where no other handle takes the
  // press: inside its square or within its reach of the outline; none
  // while its plane is seen edge-on (not drawn then).
  for (std::size_t i = 0; i < m_handles.size(); ++i) {
    const Manipulator& m = m_handles[i].manipulator;
    if (m.kind != Manipulator::Kind::Plane || seenEdgeOn(m)) {
      continue;
    }
    const Drawn drawn = draw(m_handles[i]);
    if (!drawn.valid || drawn.ring.size() < 2) {
      continue;
    }
    double edge = std::numeric_limits<double>::infinity();
    for (int k = 0; k + 1 < drawn.ring.size(); ++k) {
      edge = std::min(edge, handleSegmentDistance(position, drawn.ring[k], drawn.ring[k + 1]));
    }
    const double beyond =
        drawn.ring.containsPoint(position, Qt::OddEvenFill) ? -edge - 1.0 : edge - planeSizeOf(m).reach;
    if (beyond < nearest) {
      nearest = beyond;
      best = static_cast<int>(i);
    }
  }
  return best;
}

std::pair<double, double> ManipulatorOverlay::planeValues(const Handle& handle, const QPointF& position) const {
  // In the plane as the screen shows it near its origin: the pointer less
  // where it grabbed the square, from the origin, as u millimetres along
  // `direction` and v along `reference` (mitcad#5529), as an arrow reads
  // its value along its line on the screen.
  const Manipulator& m = handle.manipulator;
  const QPointF a = m_viewer.toWidgetF(m.origin);
  const QPointF along = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.direction))) - a;
  const QPointF across = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.reference))) - a;
  const double det = along.x() * across.y() - along.y() * across.x();
  if (std::abs(det) < 1e-6) {
    return {handle.value, m.partnerValue}; // seen edge-on
  }
  const QPointF p = position - m_grab - a;
  const double u = (p.x() * across.y() - p.y() * across.x()) / det;
  const double v = (along.x() * p.y() - along.y() * p.x()) / det;
  const double factor = std::abs(m.factor) > 1e-12 ? m.factor : 1.0;
  // Each value rounded as an arrow's, by the step fixed when the drag
  // began (mitcad#1431).
  const double step = m_dragStep > 0.0 ? m_dragStep : arrowStep(handle).step;
  const auto snapped = [&m, step](double raw) {
    return step > 0.0 ? bounded(m, std::round(raw / step) * step) : bounded(m, raw);
  };
  return {snapped(m.base + u / factor), snapped(v / factor)};
}

int ManipulatorOverlay::arrowAt(int index, int box) const {
  // A value box under the pointer has its own tooltip (mitcad#1181).
  if (index < 0 || box >= 0 || static_cast<std::size_t>(index) >= m_handles.size()) {
    return -1;
  }
  const Handle& handle = m_handles[static_cast<std::size_t>(index)];
  return handle.manipulator.kind == Manipulator::Kind::Arrow && !handle.key.isEmpty() ? index : -1;
}

void ManipulatorOverlay::pointArrow(int index) {
  const QString key = index >= 0 ? m_handles[static_cast<std::size_t>(index)].key : QString();
  if (!m_tipShown.isEmpty()) {
    // A tooltip shown goes with the arrow, or says the next arrow's field
    // where the pointer went straight on to it.
    if (index >= 0 && m_pointerIn) {
      showArrowTip(index, m_viewer.mapToGlobal(m_pointer.toPoint()));
    } else {
      QToolTip::hideText();
      m_tipShown.clear();
      m_tipText.clear();
    }
  }
  if (key == m_pointed) {
    return;
  }
  m_pointed = key;
  // For UI tests: the value input whose arrow the pointer is on.
  qDebug().noquote() << (key.isEmpty() ? QStringLiteral("Handle pointed %1: none").arg(m_command)
                                       : QStringLiteral("Handle pointed %1 %2").arg(m_command, key));
  emit arrowPointed(key);
}

void ManipulatorOverlay::showArrowTip(int index, const QPoint& global) {
  const Handle& handle = m_handles[static_cast<std::size_t>(index)];
  QString text = handle.field.isEmpty() ? handle.label : handle.field;
  if (text.isEmpty()) {
    return;
  }
  if (handle.manipulator.byName) {
    text = (nameDrags(handle.manipulator) ? tr("%1: drag it, or click to type a value") : tr("%1: click to type a value"))
               .arg(text);
  }
  // Gone once the pointer leaves the arrow's reach, as the drag's hit test
  // takes it (handleAt).
  QRect area;
  const Drawn drawn = draw(handle);
  if (drawn.valid) {
    const double reach = handle.manipulator.byName ? 0.0 : arrowReach(handle.manipulator);
    const QRectF arrow = handle.manipulator.byName ? drawn.name : QRectF(drawn.handle, drawn.tip).normalized();
    area = arrow.adjusted(-reach, -reach, reach, reach).toAlignedRect();
  }
  // Through the 3D view's tips: never in the way of a click (mitcad#4105).
  showViewToolTip(global, text, &m_viewer, area);
  if (handle.key != m_tipShown || text != m_tipText) {
    qDebug().noquote() << QStringLiteral("Handle tooltip %1 %2: %3").arg(m_command, handle.key, text);
  }
  m_tipShown = handle.key;
  m_tipText = text;
}

ManipulatorOverlay::DragValue ManipulatorOverlay::valueAt(const Handle& handle, const QPointF& position) {
  const Manipulator& m = handle.manipulator;
  if (m.kind == Manipulator::Kind::Arrow) {
    // Along the arrow's line on the screen: a millimetre is this long.
    const gp_Pnt start = startOf(handle);
    const QPointF a = m_viewer.toWidgetF(start);
    const QPointF b = m_viewer.toWidgetF(start.Translated(gp_Vec(m.direction)));
    const QPointF ab = b - a;
    const double length2 = QPointF::dotProduct(ab, ab);
    if (length2 < 1e-4) {
      return {handle.value, handle.value}; // looking along the arrow
    }
    // Where the arrow was grabbed, not its base, follows the cursor. An
    // arrow kept clear of its origin (mitcad#2508): the value whose knob
    // is drawn there, so that the first move takes it from where it was
    // grabbed, not from its value's own point.
    const double factor = std::abs(m.factor) > 1e-12 ? m.factor : 1.0;
    double along = QPointF::dotProduct(position - m_grab - a, ab) / length2;
    if (m.clearOfOrigin) {
      const double pixels = std::sqrt(length2);
      along = clearValue(along * pixels, clearLift(m)) / pixels;
    }
    const double raw = bounded(m, m.base + along / factor);
    // A value it stops at (Manipulator::snapValues, mitcad#5789): the
    // nearest within 10 px on the screen, that value itself.
    {
      const double pixelsPerValue = std::sqrt(length2) * std::abs(factor);
      const double* nearest = nullptr;
      double best = 10.0;
      for (const double& snap : m.snapValues) {
        const double pixels = std::abs(snap - raw) * pixelsPerValue;
        if (std::isfinite(snap) && pixels <= best && bounded(m, snap) == snap) {
          best = pixels;
          nearest = &snap;
        }
      }
      if (nearest != nullptr) {
        return {*nearest, *nearest};
      }
    }
    // The step fixed when the drag began (mitcad#1431); a value asked
    // for outside a drag at the step it would take now.
    const double step = m_dragStep > 0.0 ? m_dragStep : arrowStep(handle).step;
    return {bounded(m, std::round(raw / step) * step), raw};
  }
  const double angle = ringAngle(handle, position);
  if (!std::isfinite(angle)) {
    return {handle.value, handle.value}; // the ring is edge-on
  }
  // Continuous from where the drag began, in whole degrees.
  double turn = angle - m_angleLast;
  while (turn > kPi) {
    turn -= 2.0 * kPi;
  }
  while (turn < -kPi) {
    turn += 2.0 * kPi;
  }
  m_angleLast = angle;
  m_turned += turn;
  const double factor = ringFactor(m);
  double raw = m_dragStart + m_turned / factor;
  if (const double held = bounded(m, raw); held != raw) {
    // Turned past a bound (mitcad#3098: a joint's limit): it stays there,
    // and the turn past it is forgotten, so that turning back moves it
    // back at once.
    raw = held;
    m_turned = (raw - m_dragStart) * factor;
  }
  if (std::abs(factor - 1.0) > 1e-12) {
    // A length along an arc (mitcad#1850): by the zoom's step at the ring.
    const double step = niceHandleStep(3.0 * pixelSize(m.origin));
    return {bounded(m, step > 0.0 ? std::round(raw / step) * step : raw), raw};
  }
  // Whole degrees, or the ring's own steps (mitcad#7161).
  double step = kPi / 180.0;
  if (m.ringStep > 0.0) {
    step = m_dragFine && m.ringFine > 0.0 ? m.ringFine : m.ringStep;
  }
  return {bounded(m, std::round(raw / step) * step), raw};
}

ManipulatorOverlay::ArrowStep ManipulatorOverlay::arrowStep(const Handle& handle) const {
  // About three pixels of the view along the arrow, in the value's unit;
  // finer by the geometry's size, else the value the drag starts from
  // (HandleStep.hpp, mitcad#1431).
  const Manipulator& m = handle.manipulator;
  const double factor = std::abs(m.factor) > 1e-12 ? std::abs(m.factor) : 1.0;
  HandleStepInput input;
  input.zoom = 3.0 * pixelSize(m.origin) / factor;
  input.scale = m.scale;
  if (handle.length && m.valueScale) {
    input.value = m_drag >= 0 ? m_dragStart : handle.value;
  }
  input.finest = handle.finest;
  return {handleStep(input), niceHandleStep(input.zoom)};
}

double ManipulatorOverlay::ringAngle(const Handle& handle, const QPointF& position) const {
  // In the ring's plane as the screen shows it: position = c + u r + v s.
  const Manipulator& m = handle.manipulator;
  const gp_Vec cross = gp_Vec(m.direction).Crossed(gp_Vec(m.reference));
  if (m.kind != Manipulator::Kind::Ring || cross.Magnitude() < 1e-9) {
    return std::numeric_limits<double>::quiet_NaN();
  }
  const double radius = ringRadius(m);
  const gp_Dir side(cross);
  const QPointF c = m_viewer.toWidgetF(m.origin);
  const QPointF r = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(m.reference) * radius)) - c;
  const QPointF s = m_viewer.toWidgetF(m.origin.Translated(gp_Vec(side) * radius)) - c;
  const double det = r.x() * s.y() - r.y() * s.x();
  if (std::abs(det) < 1e-3) {
    return std::numeric_limits<double>::quiet_NaN();
  }
  const QPointF p = position - c;
  const double u = (p.x() * s.y() - p.y() * s.x()) / det;
  const double v = (r.x() * p.y() - r.y() * p.x()) / det;
  return std::atan2(v, u);
}

void ManipulatorOverlay::setHandlesShown(bool shown) {
  if (shown == !isHidden()) {
    return;
  }
  setVisible(shown);
  publishBoxes(); // none while hidden
  if (shown) {
    logPlaces();
  } else {
    // Shown again, the places are logged again, also where they were
    // (mitcad#1844: a set-aside command's handles back).
    m_logged.clear();
  }
}

void ManipulatorOverlay::setHandlesHeld(bool held) {
  if (held == m_held) {
    return;
  }
  m_held = held;
  if (held) {
    // As a hide leaves them (hideEvent): no arrow stays pointed at.
    closeTargetList(QStringLiteral("the points are hidden"));
    m_pointerIn = false;
    pointArrow(-1);
  }
  update();
  publishBoxes(); // none while held
  // Held, the picks' markers alone; released, every place again, also
  // where it was (as setHandlesShown).
  m_logged.clear();
  logPlaces();
}

bool ManipulatorOverlay::eventFilter(QObject* watched, QEvent* event) {
  if (m_banner && watched == m_banner.data()) {
    // The view's banner came, went or moved: the hint keeps below it.
    switch (event->type()) {
    case QEvent::Show:
    case QEvent::Hide:
    case QEvent::Move:
    case QEvent::Resize:
      placeHint();
      break;
    default:
      break;
    }
    return false;
  }
  if (watched != &m_viewer) {
    return QWidget::eventFilter(watched, event);
  }
  if (handlesHidden() && event->type() != QEvent::Resize) {
    return false; // hidden with the preview (mitcad#1421) or the command ended: the view's
  }
  // An exception must not leave a Qt event handler: a handle that cannot
  // be worked out (degenerate geometry) just takes no events.
  try {
    return viewerEvent(event);
  } catch (const std::exception& e) {
    qWarning().noquote() << "Manipulator:" << logname::text(e.what());
    m_drag = -1;
    m_pending = -1;
    m_visualValue.reset();
    pointArrow(-1);
    return false;
  }
}

bool ManipulatorOverlay::viewerEvent(QEvent* event) {
  switch (event->type()) {
  case QEvent::Resize:
    resize(m_viewer.size());
    placeHint();
    return false;
  case QEvent::ToolTip: {
    // A value box says what a click on it does (mitcad#1181).
    const auto* help = static_cast<const QHelpEvent*>(event);
    const int box = boxAt(help->pos());
    if (box < 0) {
      const int under = m_drag < 0 && m_pending < 0 ? handleAt(help->pos()) : -1;
      if (under >= 0 && isTarget(m_handles[static_cast<std::size_t>(under)].manipulator)) {
        // A pick target by its name (mitcad#7752), and how to reach those
        // behind it.
        const Handle& handle = m_handles[static_cast<std::size_t>(under)];
        const QString& name = handle.manipulator.target;
        const QPointF at = draw(handle).handle;
        showViewToolTip(help->globalPos(),
                        targetsAt(help->pos()).size() > 1
                            ? tr("%1. Press and hold to list the points here").arg(name)
                            : name,
                        &m_viewer,
                        QRectF(at - QPointF(kTargetReach, kTargetReach), QSizeF(2.0 * kTargetReach, 2.0 * kTargetReach))
                            .toAlignedRect());
        qDebug().noquote() << QStringLiteral("Target tooltip %1 %2: %3").arg(m_command, loggedKey(handle), name);
        return true;
      }
      // A value arrow names the field a drag of it changes (mitcad#3833),
      // where a press would take it (handleAt).
      const int arrow = arrowAt(under, box);
      if (arrow < 0) {
        return false;
      }
      showArrowTip(arrow, help->globalPos());
      return true;
    }
    // Through the 3D view's tips: never in the way of a click (mitcad#4105).
    showViewToolTip(help->globalPos(),
                    tr("%1: click to type a value; Enter keeps it, Esc cancels")
                        .arg(m_handles[static_cast<std::size_t>(box)].label),
                    &m_viewer, m_boxes[static_cast<std::size_t>(box)].toAlignedRect());
    return true;
  }
  case QEvent::Leave:
    // The pointer left the view: no arrow is pointed at (mitcad#3833).
    m_pointerIn = false;
    pointArrow(-1);
    if (m_drag < 0 && m_hover >= 0 &&
        (m_handles[static_cast<std::size_t>(m_hover)].manipulator.byName ||
         isTarget(m_handles[static_cast<std::size_t>(m_hover)].manipulator))) {
      m_hover = -1; // a zone's name or a pick target lit
      showNameCursor();
      update();
    }
    return false;
  case QEvent::Wheel:
    // A zoom is a navigation: the arrow pointed at moves from under the
    // pointer; the next move finds it again (mitcad#3833).
    pointArrow(-1);
    closeTargetList(QStringLiteral("the view changes"));
    return false;
  case QEvent::WindowBlocked:
    // A modal dialog took the input (a long computation's progress, P7),
    // and with it the release: a drag ends at the value it has.
    pointArrow(-1);
    closeTargetList(QStringLiteral("a dialog"));
    m_targetPress = false;
    m_pending = -1;
    m_boxKey.clear();
    if (m_drag >= 0) {
      const QString key = m_handles[static_cast<std::size_t>(m_drag)].key;
      const double value = m_handles[static_cast<std::size_t>(m_drag)].value;
      logDragFeedback();
      m_drag = -1;
      m_visualValue.reset();
      update();
      qDebug().noquote() << QStringLiteral("Manipulator %1 %2 dragged to %3 (ended by a dialog)")
                                .arg(m_command, key)
                                .arg(value, 0, 'g', 10);
      emit dragFinished(key);
    }
    return false;
  case QEvent::MouseButtonPress: {
    auto* e = static_cast<QMouseEvent*>(event);
    // A press starts a drag, a click or a navigation: the arrow's tooltip
    // and its row's highlight end (mitcad#3833).
    pointArrow(-1);
    m_targetHold.stop();
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    m_targetPress = false;
    // A value box takes the click: it edits the value (mitcad#656).
    if (const int box = boxAt(e->position()); box >= 0) {
      m_boxKey = m_handles[static_cast<std::size_t>(box)].key;
      return true;
    }
    const int at = handleAt(e->position());
    if (at < 0) {
      return false;
    }
    // A drag once the mouse moves; a click stays with the handle and does
    // nothing (mitcad#1105).
    m_pending = at;
    m_pressAt = e->position();
    // Held still over several pick targets, it lists them (mitcad#7752).
    if (isTarget(m_handles[static_cast<std::size_t>(at)].manipulator) && targetsAt(m_pressAt).size() > 1) {
      m_targetHold.start();
    }
    m_visualValue.reset();
    m_dragMoves = m_semanticChanges = m_visualUpdates = m_dragPaints = 0;
    return true;
  }
  case QEvent::MouseMove: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (!m_boxKey.isEmpty()) {
      return true; // a value box held: its click comes with the release
    }
    if (m_targetPress) {
      return true; // the press that opened the targets' list, held
    }
    if (m_pending >= 0 || m_drag >= 0) { ++m_dragMoves; }
    if (m_pending >= 0 && m_drag < 0) {
      const QPointF moved = e->position() - m_pressAt;
      if (std::hypot(moved.x(), moved.y()) >= 3.0) {
        m_targetHold.stop(); // not held still
      }
      if (std::hypot(moved.x(), moved.y()) < 3.0 ||
          m_handles[static_cast<std::size_t>(m_pending)].manipulator.kind == Manipulator::Kind::Toggle) {
        return true; // a toggle is clicked, not dragged
      }
      if (const Manipulator& named = m_handles[static_cast<std::size_t>(m_pending)].manipulator;
          named.byName && !nameDrags(named)) {
        return true; // so is a height's name seen from straight above
      }
      m_drag = m_pending;
      m_pending = -1;
      const Handle& handle = m_handles[static_cast<std::size_t>(m_drag)];
      m_dragStart = handle.value;
      m_dragSent = handle.value;
      // An arrow keeps the point grabbed under the cursor; a ring turns by
      // as much as the cursor turns about it from where it was pressed. An
      // arrow drawn clear of its origin (mitcad#2481) is grabbed where it
      // is drawn, so that it ends where the pointer is released; valueAt
      // gives the value whose knob is drawn under it (mitcad#2508).
      m_grab = m_pressAt - draw(handle).handle;
      m_nameStart.reset();
      if (handle.manipulator.byName) {
        // From its zone's height, wherever its name is drawn.
        const Manipulator& m = handle.manipulator;
        m_nameStart = startOf(handle);
        m_grab = m_pressAt -
                 m_viewer.toWidgetF(m_nameStart->Translated(gp_Vec(m.direction) * ((handle.value - m.base) * m.factor)));
      }
      m_angleLast = ringAngle(handle, m_pressAt);
      m_turned = 0.0;
      m_visualValue = handle.value;
      m_dragStep = 0.0;
      m_firstMove = true;
      // For UI tests: the color it is drawn in while dragged (mitcad#1707).
      qDebug().noquote() << QStringLiteral("Handle drag %1 %2: color %3")
                                .arg(m_command, loggedKey(handle), colorRoleName(activeRole(handle.manipulator)));
      if (handle.manipulator.kind == Manipulator::Kind::Plane) {
        // A plane's square (mitcad#5529): the point its values put it at
        // keeps where it was from the pointer, as an arrow's grab; no
        // continuous feedback of its own (planeValues).
        m_grab = m_pressAt - draw(handle).origin;
        m_visualValue.reset();
      }
      if (handle.manipulator.kind == Manipulator::Kind::Arrow || handle.manipulator.kind == Manipulator::Kind::Plane) {
        // One step for the whole drag (mitcad#1431), logged for the UI
        // tests with the zoom's step it may be finer than.
        const ArrowStep step = arrowStep(handle);
        m_dragStep = step.step;
        qDebug().noquote() << QStringLiteral("Manipulator %1 %2 drag step %3 (zoom step %4)")
                                  .arg(m_command, handle.key)
                                  .arg(step.step, 0, 'g', 6)
                                  .arg(step.zoom, 0, 'g', 6);
      }
      // The command keeps its inputs as they are now (InputDef::onHandleDrag).
      const QString started = handle.key;
      emit dragStarted(started, handle.manipulator.element);
      // The live value's box from the drag's first move (mitcad#4638).
      m_dragBoxLogged.clear();
      if (m_drag >= 0) {
        logDragBox();
      }
    }
    if (m_drag >= 0 && m_handles[static_cast<std::size_t>(m_drag)].manipulator.kind == Manipulator::Kind::Plane) {
      // A plane's square (mitcad#5529): both values at once, its
      // partner's first. Kept here before either goes out: the command's
      // refresh after the first may make the handles again.
      Handle& handle = m_handles[static_cast<std::size_t>(m_drag)];
      const auto [first, second] = planeValues(handle, e->position());
      const QString key = handle.key;
      const QString partner = handle.manipulator.partner;
      const bool firstChanged = first != handle.value;
      const bool secondChanged = !partner.isEmpty() && second != handle.manipulator.partnerValue;
      handle.value = first;
      handle.manipulator.partnerValue = second;
      if (firstChanged || secondChanged) {
        ++m_visualUpdates;
        update();
      }
      if (secondChanged) {
        ++m_semanticChanges;
        emit dragged(partner, second);
      }
      if (firstChanged && m_drag >= 0) {
        ++m_semanticChanges;
        emit dragged(key, first);
      }
      if ((firstChanged || secondChanged) && m_drag >= 0) {
        emit dragMoved(key);
      }
      return true;
    }
    if (m_drag >= 0) {
      Handle& handle = m_handles[static_cast<std::size_t>(m_drag)];
      m_dragFine = valueStepFactor(e->modifiers(), kMacKeys) == 0.1;
      const DragValue value = valueAt(handle, e->position());
      if (std::exchange(m_firstMove, false) && handle.manipulator.kind == Manipulator::Kind::Arrow) {
        // For UI tests (mitcad#2508): how far the drag's first move took
        // the pointer along the arrow and the value's point, in pixels on
        // the screen; a value that jumps moves much further.
        const Manipulator& m = handle.manipulator;
        const gp_Pnt start = startOf(handle);
        const QPointF a = m_viewer.toWidgetF(start);
        const QPointF ab = m_viewer.toWidgetF(start.Translated(gp_Vec(m.direction))) - a;
        const double pixels = std::hypot(ab.x(), ab.y());
        if (pixels > 1e-2) {
          const double pointer = QPointF::dotProduct(e->position() - m_pressAt, ab) / pixels;
          const double factor = std::abs(m.factor) > 1e-12 ? m.factor : 1.0;
          const double moved = (value.continuous - m_dragStart) * factor * pixels;
          qDebug().noquote() << QStringLiteral("Handle first move %1 %2: %3 px along the arrow, the value %4 px")
                                    .arg(m_command, handle.key)
                                    .arg(pointer, 0, 'f', 1)
                                    .arg(moved, 0, 'f', 1);
        }
      }
      const bool moved = !m_visualValue || *m_visualValue != value.continuous;
      if (moved) {
        m_visualValue = value.continuous;
        ++m_visualUpdates;
        update();
      }
      const QString key = handle.key;
      // Also when the command made its handles again with another value of
      // the input than the one dragged to (a Free Move ring whose own angle
      // stays, mitcad#6118) and the drag comes to that value: turned back to
      // its start, the ring's last step was never sent.
      if (value.snapped != handle.value || value.snapped != m_dragSent) {
        // Counted once: a preview installed while this value waited for the
        // model made the handles again at the value before it, and the next
        // move sends the same value again (mitcad#7805).
        if (value.snapped != m_dragSent) {
          ++m_semanticChanges;
        }
        handle.value = value.snapped;
        m_dragSent = value.snapped;
        emit dragged(key, value.snapped);
      }
      if (moved && m_drag >= 0) {
        emit dragMoved(key); // a value editor kept open follows (mitcad#4638)
      }
      return true;
    }
    // No handle hovers while a button the view took is held, an orbit's or a
    // pan's (mitcad#3481): the pointer passes over the handles on its way,
    // and each change laid the boxes out and logged the places again. The
    // next move with the buttons up finds the hover.
    if (e->buttons() != Qt::NoButton) {
      return false;
    }
    const int hover = handleAt(e->position());
    const int boxHover = boxAt(e->position());
    if (hover != m_hover || boxHover != m_boxHover) {
      if (hover != m_hover) {
        // For UI tests: the handle under the mouse and the color it is
        // drawn in now (mitcad#1707).
        if (hover >= 0) {
          const Handle& handle = m_handles[static_cast<std::size_t>(hover)];
          qDebug().noquote() << QStringLiteral("Handle hover %1 %2: color %3")
                                    .arg(m_command, loggedKey(handle), colorRoleName(activeRole(handle.manipulator)));
        } else {
          qDebug().noquote() << QStringLiteral("Handle hover %1: none").arg(m_command);
        }
      }
      // A box shown only while its handle or itself is under the mouse
      // comes or goes (Manipulator::boxAtZero).
      m_hover = hover;
      m_boxHover = boxHover;
      showNameCursor();
      publishBoxes();
      update();
      logPlaces();
    }
    // A value arrow under the pointer names its field: the field's row
    // highlighted, its tooltip after the usual delay (mitcad#3833).
    m_pointer = e->position();
    m_pointerIn = true;
    pointArrow(arrowAt(hover, boxHover));
    return false;
  }
  case QEvent::MouseButtonRelease: {
    auto* e = static_cast<QMouseEvent*>(event);
    if (e->button() != Qt::LeftButton) {
      return false;
    }
    if (!m_boxKey.isEmpty()) {
      const QString key = std::exchange(m_boxKey, QString());
      const int box = boxAt(e->position());
      if (box >= 0 && m_handles[static_cast<std::size_t>(box)].key == key) {
        const QPoint centre = m_boxes[static_cast<std::size_t>(box)].center().toPoint();
        qDebug().noquote() << QStringLiteral("Value box %1 %2 clicked").arg(m_command, key);
        emit valueBoxClicked(key, centre);
      }
      return true;
    }
    m_targetHold.stop();
    if (std::exchange(m_targetPress, false)) {
      return true; // it opened the targets' list: no click
    }
    if (m_pending >= 0 &&
        m_handles[static_cast<std::size_t>(m_pending)].manipulator.kind == Manipulator::Kind::Toggle) {
      // A pattern's instance turned on or off (P9).
      const Handle& handle = m_handles[static_cast<std::size_t>(m_pending)];
      m_pending = -1;
      qDebug().noquote() << QStringLiteral("Manipulator %1 %2.%3 toggled")
                                .arg(m_command, handle.key)
                                .arg(handle.manipulator.element);
      emit toggled(handle.key, handle.manipulator.element, e->modifiers());
      return true;
    }
    if (m_pending >= 0) {
      // Not dragged: the press was meant for the handle, so the click does
      // nothing. It never goes on to the view, where it would pick what is
      // under the handle or turn the view on the orientation cube
      // (mitcad#1105).
      const Handle& handle = m_handles[static_cast<std::size_t>(m_pending)];
      const QString key = handle.key;
      m_pending = -1;
      qDebug().noquote() << QStringLiteral("Manipulator %1 %2 clicked without a drag: kept by the handle")
                                .arg(m_command, key);
      // An arrow's or a ring's click opens a value editor at its knob
      // (mitcad#3828); the command decides whether its input takes one.
      if (handle.manipulator.kind == Manipulator::Kind::Arrow || handle.manipulator.kind == Manipulator::Kind::Ring) {
        QPoint knob = e->position().toPoint();
        try {
          if (const Drawn drawn = draw(handle); drawn.valid) {
            knob = drawn.handle.toPoint();
          }
        } catch (const std::exception&) {
          // Degenerate: where the click was.
        }
        if (handle.manipulator.byName) {
          emit valueBoxClicked(key, knob); // over the name
          return true;
        }
        emit handleClicked(key, knob);
      }
      return true;
    }
    if (m_drag < 0) {
      return false;
    }
    const Handle& released = m_handles[static_cast<std::size_t>(m_drag)];
    const QString key = released.key;
    const double value = released.value;
    // A plane's square (mitcad#5529): both its values.
    const QString logged = released.manipulator.kind == Manipulator::Kind::Plane
                               ? QStringLiteral("%1, %2")
                                     .arg(value, 0, 'g', 10)
                                     .arg(released.manipulator.partnerValue, 0, 'g', 10)
                               : QString::number(value, 'g', 10);
    const QString name = loggedKey(released);
    logDragFeedback();
    m_drag = -1;
    m_visualValue.reset();
    update();
    qDebug().noquote() << QStringLiteral("Manipulator %1 %2 dragged to %3").arg(m_command, name, logged);
    emit dragFinished(key);
    logPlaces();
    emit dragReleased(key); // its field takes the keyboard (mitcad#3828)
    return true;
  }
  default:
    return false;
  }
}

void ManipulatorOverlay::paintEvent(QPaintEvent*) {
  if (m_drag >= 0) { ++m_dragPaints; }
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  layoutBoxes(); // the dragged value's box where its handle is now
  // Held with the preview (Ctrl held, mitcad#4873): only the picks'
  // markers, below.
  const std::vector<std::vector<gp_Pnt>> noLines;
  const std::vector<ViewZone> noZones;
  // Lines of the command's own (a belt's pitch line, mitcad#656).
  painter.setPen(QPen(QColor(0x1f, 0x9d, 0x8b), 1.6));
  painter.setBrush(Qt::NoBrush);
  for (const std::vector<gp_Pnt>& line : m_held ? noLines : m_lines) {
    QPolygonF points;
    for (const gp_Pnt& point : line) {
      points << m_viewer.toWidgetF(point);
    }
    painter.drawPolyline(points);
  }
  // And in colours of their own (mitcad#3997: a grid's cells under the
  // pointer or a drag), a filled one faintly filled.
  const int zoneAt = m_drag >= 0 ? m_drag : m_pending >= 0 ? m_pending : m_hover;
  for (const ViewZone& zone : m_held ? noZones : m_zones) {
    // Strong while its name is under the mouse or dragged.
    const bool lit = !zone.key.isEmpty() && zoneAt >= 0 &&
                     m_handles[static_cast<std::size_t>(zoneAt)].manipulator.byName &&
                     m_handles[static_cast<std::size_t>(zoneAt)].key == zone.key;
    const float opacity = lit ? std::max(zone.fill, kLitZone) : zone.fill;
    QPolygonF points;
    for (const gp_Pnt& point : zone.points) {
      points << m_viewer.toWidgetF(point);
    }
    const QColor color = viewColor(zone.role, false);
    // A faint zone (a CAM height plane not in use) with a thin line.
    painter.setPen(QPen(color, zone.filled && opacity < 0.15F ? 1.0 : 2.0));
    if (zone.filled && zone.closed) {
      QColor fill = color;
      fill.setAlphaF(opacity);
      painter.setBrush(fill);
    } else {
      painter.setBrush(Qt::NoBrush);
    }
    if (zone.closed) {
      painter.drawPolygon(points);
    } else {
      painter.drawPolyline(points);
    }
  }
  // The zones' names (the CAM height planes', user 2026-12-15).
  drawZoneNames(painter);
  painter.setBrush(Qt::NoBrush);
  // The numbered dots last, over the arrows (mitcad#7196).
  std::vector<std::size_t> order(m_handles.size());
  std::iota(order.begin(), order.end(), std::size_t{0});
  std::stable_partition(order.begin(), order.end(),
                        [this](std::size_t at) { return !isNumberedDot(m_handles[at].manipulator); });
  // The pick targets over them (mitcad#7752), the nearest to the viewer on
  // top, as a click takes them, the one under the pointer over all.
  const auto lit = [this](std::size_t at) {
    if (m_targetRow < 0 || m_targetRow >= static_cast<int>(m_targetRows.size())) {
      return static_cast<int>(at) == m_hover;
    }
    // The list's row under the pointer.
    const auto& [key, element] = m_targetRows[static_cast<std::size_t>(m_targetRow)];
    return m_handles[at].key == key && m_handles[at].manipulator.element == element;
  };
  const auto targets = std::stable_partition(order.begin(), order.end(), [this](std::size_t at) {
    return !isTarget(m_handles[at].manipulator);
  });
  std::stable_sort(targets, order.end(), [this, &lit](std::size_t a, std::size_t b) {
    const bool litA = lit(a);
    const bool litB = lit(b);
    return litA != litB ? litB : depthOf(m_handles[a]) > depthOf(m_handles[b]);
  });
  double targetDot = kTargetRadius;
  if (targets != order.end()) {
    try {
      targetDot = targetRadius();
    } catch (const std::exception&) {
      // degenerate: the usual size
    }
  }
  for (const std::size_t i : order) {
    if (m_handles[i].manipulator.byName) {
      continue; // its zone's name, above
    }
    if (m_held &&
        !(m_handles[i].manipulator.kind == Manipulator::Kind::Marker && m_handles[i].tint.isValid())) {
      continue;
    }
    Drawn drawn;
    Drawn snapped;
    try {
      snapped = draw(m_handles[i]);
      drawn = snapped;
      if (static_cast<int>(i) == m_drag && m_visualValue && *m_visualValue != m_handles[i].value) {
        Handle visual = m_handles[i];
        visual.value = *m_visualValue;
        drawn = draw(visual);
      }
    } catch (const std::exception&) {
      continue; // degenerate: not drawn
    }
    if (!drawn.valid) {
      continue;
    }
    const bool active = static_cast<int>(i) == m_drag || static_cast<int>(i) == m_hover;
    const QColor highlight = activeColor(m_handles[i].manipulator);
    const QColor color = active ? highlight : handleColor(m_handles[i].manipulator);
    // Seen edge-on and not under the mouse: fainter (mitcad#1707), Free
    // Move's; the other commands' handles are drawn as they were. A large
    // arrow seen end-on takes no press (handleAt), so it is not drawn
    // either (mitcad#3895: no handle is drawn that cannot be dragged); a
    // ring seen edge-on still turns, faint.
    const bool faint = !active && m_handles[i].manipulator.large && seenEdgeOn(m_handles[i].manipulator);
    if (faint && m_handles[i].manipulator.kind == Manipulator::Kind::Arrow) {
      continue;
    }
    // A plane seen edge-on takes no press: not drawn (mitcad#5529).
    if (m_handles[i].manipulator.kind == Manipulator::Kind::Plane && seenEdgeOn(m_handles[i].manipulator)) {
      continue;
    }
    painter.setOpacity(faint ? kFaintOpacity : 1.0);
    // A quiet handle's line from its origin and its arc only while it or
    // its box is under the mouse or dragged (mitcad#1747).
    const bool lined = !m_handles[i].manipulator.quiet || isActive(static_cast<int>(i));
    if (m_handles[i].manipulator.kind == Manipulator::Kind::Marker && m_handles[i].manipulator.pointing &&
        !m_handles[i].tint.isValid()) {
      // A construction plane's normal (mitcad#2048), a path's or a slide's
      // direction: an arrow in the view's marker ink, by its background
      // (mitcad#6564).
      const bool away = gp_Vec(m_handles[i].manipulator.direction).Dot(gp_Vec(m_viewer.viewDirection())) > 0.0;
      drawPointingMarker(painter, {drawn.origin, drawn.tip, away, m_handles[i].manipulator.text},
                         m_viewer.backgroundDark());
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Marker && m_handles[i].tint.isValid()) {
      // A pick's marker (mitcad#3467): a dot in its input's colour in a
      // white ring over the dark halo, so that it reads on a light and a
      // dark background and over the curve it marks whatever the colour;
      // provisional (what a click would take), a hollow dashed ring of the
      // input's hover colour round a small dot. The shape and the label
      // ("End 1") tell them apart without the colour.
      const Handle& pick = m_handles[i];
      const QPointF at = drawn.handle;
      const bool pointing = pick.manipulator.pointing && drawn.tip != drawn.origin;
      if (pointing) {
        // A pick's marker that points (mitcad#4350: a joint origin's Z
        // axis): an arrow of the same colour from the ring's edge out, the
        // ring drawn over its start; seen end-on, the ring alone.
        const QPointF along = unit(drawn.tip - drawn.origin);
        const QPointF across(-along.y(), along.x());
        const QPointF start = drawn.origin + along * 8.0;
        const QPointF tip = drawn.origin + along * (kPointerLength + 8.0);
        painter.setBrush(Qt::NoBrush);
        haloed(painter, QPen(pick.tint, 2.0, Qt::SolidLine, Qt::RoundCap),
               [&painter, &start, &tip] { painter.drawLine(start, tip); });
        QPolygonF head;
        head << tip + along * 8.0 << tip + across * 4.5 << tip - across * 4.5;
        painter.setPen(QPen(kHalo, 1.5));
        painter.setBrush(pick.tint);
        painter.drawPolygon(head);
      }
      if (pick.provisional) {
        painter.setBrush(Qt::NoBrush);
        haloed(painter, QPen(pick.tint, 2.5, Qt::DashLine, Qt::FlatCap),
               [&painter, &at] { painter.drawEllipse(at, 8.0, 8.0); });
        painter.setPen(QPen(kHalo, 1.5));
        painter.setBrush(pick.tint);
        painter.drawEllipse(at, 3.0, 3.0);
      } else {
        painter.setPen(QPen(kHalo, 1.0 + kHaloExtra));
        painter.setBrush(QColor(Qt::white));
        painter.drawEllipse(at, 8.0, 8.0);
        painter.setPen(Qt::NoPen);
        painter.setBrush(pick.tint);
        painter.drawEllipse(at, 5.5, 5.5);
      }
      if (!pick.manipulator.text.isEmpty()) {
        // Its caption beside it, away from the arrow (mitcad#4350).
        pointerCaption(painter, drawn.origin, drawn.tip, pick.manipulator.text, pick.tint);
      } else {
        markerLabel(painter, at, pick.label, pick.tint);
      }
    } else if (m_handles[i].manipulator.measuredTo) {
      // A size to read (mitcad#7307): a line between two short bars, no
      // knob or head, as nothing of it is dragged; its box below.
      painter.setBrush(Qt::NoBrush);
      const QPointF line = unit(drawn.tip - drawn.origin);
      const QPointF bar(-line.y() * 6.0, line.x() * 6.0);
      haloed(painter, QPen(color, 1.4), [&painter, &drawn, &bar] {
        painter.drawLine(drawn.origin, drawn.tip);
        painter.drawLine(drawn.origin - bar, drawn.origin + bar);
        painter.drawLine(drawn.tip - bar, drawn.tip + bar);
      });
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Marker) {
      const QPointF at = drawn.handle;
      painter.setPen(QPen(kInk, 2.0));
      painter.setBrush(QColor(0xff, 0xd1, 0x80));
      painter.drawEllipse(at, 7.0, 7.0);
      painter.drawLine(at + QPointF(-11, 0), at + QPointF(11, 0));
      painter.drawLine(at + QPointF(0, -11), at + QPointF(0, 11));
      markerLabel(painter, at, m_handles[i].label, QColor());
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Toggle && drawn.tip != drawn.handle) {
      // A pointing toggle (a Contour's outline, mitcad#3018): an arrow from
      // a dot on the line to the side it stands for, which a click turns
      // over.
      painter.setBrush(Qt::NoBrush);
      haloed(painter, QPen(color, 3.0, Qt::SolidLine, Qt::RoundCap),
             [&painter, &drawn] { painter.drawLine(drawn.handle, drawn.tip); });
      const QPointF along = unit(drawn.tip - drawn.handle);
      const QPointF across(-along.y(), along.x());
      QPolygonF head;
      head << drawn.tip + along * 11.0 << drawn.tip + across * 6.5 << drawn.tip - across * 6.5;
      painter.setPen(QPen(kHalo, 1.5));
      painter.setBrush(color);
      painter.drawPolygon(head);
      painter.drawEllipse(drawn.handle, 3.5, 3.5);
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Toggle &&
               !m_handles[i].manipulator.text.isEmpty()) {
      // A numbered toggle (Bend Order's bend lines, mitcad#3379): its text
      // in a dot as large as it needs, filled while it is on.
      const Manipulator& m = m_handles[i].manipulator;
      const double radius = numberedDotRadius(painter.fontMetrics(), m.text);
      const QColor outline = active ? highlight : kInk;
      if (drawn.handle != drawn.origin) {
        // From what it numbers to the dot beside it (mitcad#7196).
        painter.setPen(QPen(QColor(Qt::white), kDotLineEdge, Qt::SolidLine, Qt::RoundCap));
        painter.drawLine(drawn.origin, drawn.handle);
        painter.setPen(QPen(outline, kDotLine, Qt::SolidLine, Qt::RoundCap));
        painter.drawLine(drawn.origin, drawn.handle);
      }
      painter.setPen(QPen(outline, 1.5));
      painter.setBrush(m.on ? color : QColor(Qt::white));
      painter.drawEllipse(drawn.handle, radius, radius);
      painter.setPen(m.on ? QColor(Qt::white) : kInk);
      painter.drawText(QRectF(drawn.handle - QPointF(radius, radius), QSizeF(2.0 * radius, 2.0 * radius)),
                       Qt::AlignCenter, m.text);
    } else if (isTarget(m_handles[i].manipulator)) {
      // A pick target (mitcad#7752): the chosen one in the selection's blue
      // in a white ring, so that it shows round a dot in front of it too;
      // the others white; the one a click takes in the hover's color.
      const bool pointed = lit(i);
      const QColor hovered = viewColor(ColorRole::Hover, false);
      double radius = targetDot;
      if (m_handles[i].manipulator.on) {
        painter.setPen(QPen(kInk, 1.0));
        painter.setBrush(pointed ? hovered : QColor(Qt::white));
        painter.drawEllipse(drawn.handle, radius + kTargetRing, radius + kTargetRing);
        painter.setPen(Qt::NoPen);
        painter.setBrush(kActiveColor);
        painter.drawEllipse(drawn.handle, radius + 1.0, radius + 1.0);
      } else {
        radius += pointed ? 1.5 : 0.0;
        painter.setPen(QPen(kInk, 1.5));
        painter.setBrush(pointed ? hovered : QColor(Qt::white));
        painter.drawEllipse(drawn.handle, radius, radius);
      }
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Toggle) {
      // A pattern's instance (P9): filled while it is made, hollow when
      // suppressed.
      painter.setPen(QPen(active ? highlight : kInk, 1.5));
      painter.setBrush(m_handles[i].manipulator.on ? color : QColor(Qt::white));
      painter.drawEllipse(drawn.handle, 6.0, 6.0);
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Plane) {
      // A plane's square (mitcad#5529): faintly filled in its color, its
      // outline over the dark halo; hovered or dragged more strongly.
      QColor fill = color;
      fill.setAlphaF(active ? 0.6F : 0.35F);
      painter.setPen(Qt::NoPen);
      painter.setBrush(fill);
      painter.drawPolygon(drawn.ring);
      painter.setBrush(Qt::NoBrush);
      haloed(painter, QPen(color, active ? 2.5 : 1.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin),
             [&painter, &drawn] { painter.drawPolyline(drawn.ring); });
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Arrow && m_handles[i].manipulator.square) {
      // A square knob on a line from its origin (mitcad#8224), over the halo.
      const HandleSize size = sizeOf(m_handles[i].manipulator);
      painter.setBrush(Qt::NoBrush);
      haloed(painter, QPen(color, size.line, Qt::SolidLine, Qt::RoundCap),
             [&painter, &drawn] { painter.drawLine(drawn.origin, drawn.handle); });
      painter.setPen(QPen(kHalo, 1.5));
      painter.setBrush(color);
      painter.drawRect(
          QRectF(drawn.handle - QPointF(size.knob, size.knob), QSizeF(2.0 * size.knob, 2.0 * size.knob)));
    } else if (m_handles[i].manipulator.kind == Manipulator::Kind::Arrow) {
      if (lined && m_handles[i].manipulator.valueBox) {
        // A dimension (mitcad#656): a solid line from the reference, a
        // short bar across it there.
        painter.setPen(QPen(color, 1.4));
        painter.drawLine(drawn.origin, drawn.handle);
        const QPointF line = unit(drawn.handle - drawn.origin);
        const QPointF bar(-line.y() * 6.0, line.x() * 6.0);
        painter.drawLine(drawn.origin - bar, drawn.origin + bar);
      } else if (lined) {
        painter.setPen(QPen(color, 1.0, Qt::DashLine));
        painter.drawLine(drawn.origin, drawn.handle);
      }
      // The shaft, its head and its knob over a dark halo (mitcad#1581).
      const HandleSize size = sizeOf(m_handles[i].manipulator);
      painter.setBrush(Qt::NoBrush);
      haloed(painter, QPen(color, size.shaft, Qt::SolidLine, Qt::RoundCap),
             [&painter, &drawn] { painter.drawLine(drawn.handle, drawn.tip); });
      const QPointF along = unit(drawn.tip - drawn.handle);
      const QPointF across(-along.y(), along.x());
      QPolygonF head;
      head << drawn.tip + along * (10.0 * size.scale) << drawn.tip + across * (6.0 * size.scale)
           << drawn.tip - across * (6.0 * size.scale);
      painter.setPen(QPen(kHalo, 1.5));
      painter.setBrush(color);
      painter.drawPolygon(head);
      painter.drawEllipse(drawn.handle, 3.5 * size.scale, 3.5 * size.scale);
    } else {
      const HandleSize size = sizeOf(m_handles[i].manipulator);
      painter.setBrush(Qt::NoBrush);
      haloed(painter, QPen(color, active ? size.line + 1.0 : size.line),
             [&painter, &drawn] { painter.drawPolyline(drawn.ring); });
      if (!drawn.arc.isEmpty() && lined) {
        // An angle's dimension (mitcad#656): the zero line along the
        // reference, the arc to the knob.
        painter.setPen(QPen(color, 1.4));
        painter.drawLine(drawn.origin, drawn.zero);
        haloed(painter, QPen(color, std::max(size.shaft - 1.0, 3.0), Qt::SolidLine, Qt::RoundCap),
               [&painter, &drawn] { painter.drawPolyline(drawn.arc); });
      }
      if (lined) {
        painter.setPen(QPen(color, 1.0, Qt::DashLine));
        painter.drawLine(drawn.origin, drawn.handle);
      }
      painter.setPen(QPen(kHalo, 1.5));
      painter.setBrush(color);
      painter.drawEllipse(drawn.handle, size.knob, size.knob);
    }
    if (i < m_boxes.size() && !m_boxes[i].isEmpty()) {
      // The value, where a click edits it (mitcad#656), as the layout
      // pass placed it; a thin leader back to where it belongs when the
      // pass moved it (off another box or a panel).
      const QRectF& placed = m_boxes[i];
      if (!drawn.box.isEmpty() && !placed.contains(drawn.box.center())) {
        const QPointF anchor = drawn.box.center();
        const QPointF nearest(std::clamp(anchor.x(), placed.left(), placed.right()),
                              std::clamp(anchor.y(), placed.top(), placed.bottom()));
        painter.setPen(QPen(color, 1.0));
        painter.drawLine(anchor, nearest);
        painter.setBrush(color);
        painter.drawEllipse(anchor, 2.0, 2.0);
      }
      // Under the mouse, the box stands out in the selection's blue: a
      // click there types the value (mitcad#1181; its tooltip says so).
      const bool boxHovered = static_cast<int>(i) == m_boxHover;
      painter.setPen(QPen(boxHovered ? kActiveColor : color, boxHovered ? 2.0 : 1.0));
      painter.setBrush(kBoxFill);
      painter.drawRoundedRect(m_boxes[i], 4, 4);
      painter.setPen(kInk);
      painter.drawText(m_boxes[i], Qt::AlignCenter, m_handles[i].text);
    }
    if (static_cast<int>(i) == m_drag && m_visualValue && snapped.valid) {
      // The moving arrow/knob follows the pointer continuously. This
      // separate tick and the numeric field identify what will be kept.
      painter.setPen(QPen(highlight, 1.0, Qt::DotLine));
      painter.drawLine(drawn.handle, snapped.handle);
      painter.setPen(QPen(highlight, 1.0));
      painter.setBrush(kHandleColor);
      painter.drawEllipse(snapped.handle, 2.5, 2.5);
      painter.drawText(snapped.handle + QPointF(10, 18), tr("Snapped"));
    }
  }
  painter.setOpacity(1.0);
  // The dragged value at its arrow or ring (mitcad#4638), over the
  // handles: read only, as a value box looks while its handle is dragged.
  QRectF dragBox;
  try {
    dragBox = m_held ? QRectF() : dragBoxRect();
  } catch (const std::exception&) {
    dragBox = QRectF(); // degenerate: not drawn
  }
  if (!dragBox.isEmpty()) {
    painter.setPen(QPen(kActiveColor, 1.5));
    painter.setBrush(kBoxFill);
    painter.drawRoundedRect(dragBox, 4, 4);
    painter.setPen(kInk);
    painter.drawText(dragBox, Qt::AlignCenter, m_handles[static_cast<std::size_t>(m_drag)].text);
  }
  if (!m_hint.isEmpty() && !m_held) {
    // A pill at the top of the view, over the model, below the cards
    // floating over the view's top and the view's banner (mitcad#2190).
    painter.setFont(font());
    const QRectF box = hintRect();
    painter.setPen(Qt::NoPen);
    QColor pill = kInk;
    pill.setAlpha(215);
    painter.setBrush(pill);
    // A pill on one line; wrapped, a box with the one line's round ends.
    const double radius = std::min(box.height(), QFontMetricsF(font()).height() + 14.0) / 2.0;
    painter.drawRoundedRect(box, radius, radius);
    painter.setPen(Qt::white);
    // The whole text, wrapped where the room is narrower (mitcad#5568):
    // never elided.
    const QRectF text = box.adjusted(kHintPadding, 0, -kHintPadding, 0);
    painter.drawText(text, Qt::AlignCenter | Qt::TextWordWrap, m_hint);
  }
}

void ManipulatorOverlay::logDragFeedback() const {
  if (timingLogged() && m_drag >= 0) {
    qDebug().noquote() << QStringLiteral("Manipulator feedback %1 %2: moves=%3 semantic=%4 visual=%5 paints=%6")
        .arg(m_command, m_handles[static_cast<std::size_t>(m_drag)].key)
        .arg(m_dragMoves).arg(m_semanticChanges).arg(m_visualUpdates).arg(m_dragPaints);
  }
}

void ManipulatorOverlay::logPlaces() {
  if (!isVisible()) {
    return;
  }
  layoutBoxes(); // for every user; the rest only makes the places
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  for (std::size_t index = 0; index < m_handles.size(); ++index) {
    const Handle& handle = m_handles[index];
    if (m_held && !(handle.manipulator.kind == Manipulator::Kind::Marker && handle.tint.isValid())) {
      continue; // held with the preview: the picks' markers alone (mitcad#4873)
    }
    Drawn drawn;
    try {
      drawn = draw(handle);
    } catch (const std::exception&) {
      continue;
    }
    if (!drawn.valid) {
      continue;
    }
    // Where a drag grabs it: the arrow's middle, the ring's knob.
    const QPointF grab = handle.manipulator.kind == Manipulator::Kind::Arrow
                             ? (drawn.handle + drawn.tip) / 2.0
                             : drawn.handle;
    const QPoint at = mapTo(window(), grab.toPoint());
    if (handle.manipulator.kind == Manipulator::Kind::Marker && handle.tint.isValid()) {
      // A pick's marker (mitcad#3467): where it is in the design and on the
      // screen, in which colour on which background, for UI tests.
      const gp_Pnt& point = handle.manipulator.origin;
      lines << QStringLiteral("Pick marker %1 %2%3 world %4,%5,%6 at %7,%8 color %9 on a %10 view")
                   .arg(m_command, handle.label, handle.provisional ? QStringLiteral(" provisional") : QString(),
                        worldNumber(point.X()), worldNumber(point.Y()), worldNumber(point.Z()))
                   .arg(at.x())
                   .arg(at.y())
                   .arg(handle.tint.name(), m_viewer.backgroundDark() ? QStringLiteral("dark") : QStringLiteral("light"));
      if (handle.manipulator.pointing) {
        // Which way it points in the design and its caption (mitcad#4350:
        // a joint origin's Z axis), for UI tests.
        const auto rounded = [](double value) {
          return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3);
        };
        const gp_Dir& way = handle.manipulator.direction;
        lines << QStringLiteral("Pick marker direction %1 %2: %3,%4,%5")
                     .arg(m_command, handle.label, rounded(way.X()), rounded(way.Y()), rounded(way.Z()));
        if (!handle.manipulator.text.isEmpty()) {
          lines << QStringLiteral("Pick marker caption %1 %2: %3").arg(m_command, handle.label, handle.manipulator.text);
        }
      }
      continue;
    }
    if (handle.manipulator.measuredTo) {
      // A size to read (mitcad#7307): its value, where it is measured in the
      // design and its box on the screen, for UI tests.
      const auto world = [](const gp_Pnt& p) {
        return QStringLiteral("%1,%2,%3").arg(worldNumber(p.X()), worldNumber(p.Y()), worldNumber(p.Z()));
      };
      const QRectF box = index < m_boxes.size() ? m_boxes[index] : QRectF();
      const QPoint centre = mapTo(window(), (box.isEmpty() ? drawn.handle : box.center()).toPoint());
      lines << QStringLiteral("Preview dimension %1 %2: %3 from %4 to %5 at %6,%7")
                   .arg(m_command, handle.logged.isEmpty() ? handle.label : handle.logged, handle.text,
                        world(handle.manipulator.origin), world(*handle.manipulator.measuredTo))
                   .arg(centre.x())
                   .arg(centre.y());
      continue;
    }
    if (handle.manipulator.kind == Manipulator::Kind::Marker) {
      const gp_Pnt& point = handle.manipulator.origin;
      const QString& name = handle.logged.isEmpty() ? handle.label : handle.logged;
      lines << QStringLiteral("Preview marker %1 %2 world %3,%4,%5 at %6,%7")
                   .arg(m_command, name).arg(point.X()).arg(point.Y()).arg(point.Z()).arg(at.x()).arg(at.y());
      if (handle.manipulator.pointing) {
        // Which way it points in the design, for UI tests (mitcad#2048: a
        // construction plane's normal turned over by Reverse Normal).
        const auto rounded = [](double value) {
          return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3);
        };
        const gp_Dir& way = handle.manipulator.direction;
        lines << QStringLiteral("Preview marker direction %1 %2: %3,%4,%5")
                     .arg(m_command, name, rounded(way.X()), rounded(way.Y()), rounded(way.Z()));
        // Its caption beside the arrow (mitcad#3529), for UI tests.
        if (!handle.manipulator.text.isEmpty()) {
          lines << QStringLiteral("Preview marker caption %1: %2").arg(m_command, handle.manipulator.text);
        }
        // Its ink on which background (mitcad#6564), for UI tests.
        const bool dark = m_viewer.backgroundDark();
        lines << QStringLiteral("Preview marker color %1 %2: %3 on a %4 view")
                     .arg(m_command, name, pointingMarkerInk(dark).name(),
                          dark ? QStringLiteral("dark") : QStringLiteral("light"));
      }
      continue;
    }
    // A pattern's instance "suppressed.2 (off)", one of an input's several
    // handles "width.2" (mitcad#1747), else the input.
    QString key = handle.key;
    if (handle.manipulator.kind == Manipulator::Kind::Toggle) {
      key = QStringLiteral("%1.%2%3")
                .arg(handle.key)
                .arg(handle.manipulator.element)
                .arg(handle.manipulator.on ? QString() : QStringLiteral(" (off)"));
      // A numbered toggle's text (mitcad#3379): `bends.4 (off) "2"`.
      if (!handle.manipulator.text.isEmpty()) {
        key += QStringLiteral(" \"%1\"").arg(handle.manipulator.text);
      }
    } else if (handle.manipulator.element >= 0) {
      key = QStringLiteral("%1.%2").arg(handle.key).arg(handle.manipulator.element);
    }
    if (handle.manipulator.kind == Manipulator::Kind::Plane) {
      // A plane's square (mitcad#5529) by both its inputs, "tx+ty": where a
      // drag grabs it (its middle), the point its values put it at in the
      // design and its color; seen edge-on, only that it is not there.
      const Manipulator& m = handle.manipulator;
      key = QStringLiteral("%1+%2").arg(handle.key, m.partner);
      if (seenEdgeOn(m)) {
        lines << QStringLiteral("Handle seen edge-on %1 %2: not drawn, no press").arg(m_command, key);
        continue;
      }
      lines << QStringLiteral("Manipulator %1 %2 at %3,%4").arg(m_command, key).arg(at.x()).arg(at.y());
      const gp_Pnt point = m.origin.Translated(gp_Vec(m.direction) * ((handle.value - m.base) * m.factor) +
                                               gp_Vec(m.reference) * (m.partnerValue * m.factor));
      lines << QStringLiteral("Handle world %1 %2: plane at %3,%4,%5, color %6")
                   .arg(m_command, key, worldNumber(point.X()), worldNumber(point.Y()), worldNumber(point.Z()),
                        colorRoleName(m.color));
      continue;
    }
    lines << QStringLiteral("Manipulator %1 %2 at %3,%4").arg(m_command, key).arg(at.x()).arg(at.y());
    if (handle.manipulator.kind == Manipulator::Kind::Arrow ||
        (handle.manipulator.kind == Manipulator::Kind::Toggle && handle.manipulator.pointing)) {
      // Which way the arrow points in the design, for UI tests (mitcad#958:
      // a sketch in a turned occurrence). Its own prefix, so that the
      // lines above stay the newest "Manipulator ..." of the handle.
      const auto rounded = [](double value) {
        return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3);
      };
      const gp_Dir& way = handle.manipulator.direction;
      lines << QStringLiteral("Arrow direction %1 %2: %3,%4,%5")
                   .arg(m_command, key, rounded(way.X()), rounded(way.Y()), rounded(way.Z()));
    }
    if (handle.manipulator.kind == Manipulator::Kind::Ring) {
      // What a ring turns about on the screen, for UI tests: its knob lies
      // the way the pointer does from here (mitcad#1459).
      const QPoint centre = mapTo(window(), m_viewer.toWidgetF(handle.manipulator.origin).toPoint());
      lines << QStringLiteral("Ring centre %1 %2 at %3,%4").arg(m_command, key).arg(centre.x()).arg(centre.y());
      // Which way its knob lies from there in the design (mitcad#6581).
      const Manipulator& ring = handle.manipulator;
      const gp_Vec cross = gp_Vec(ring.direction).Crossed(gp_Vec(ring.reference));
      if (cross.Magnitude() > 1e-9) {
        const double turned = ringTurn(ring, handle.value);
        const gp_Vec way = gp_Vec(ring.reference) * std::cos(turned) + cross.Normalized() * std::sin(turned);
        const auto rounded = [](double value) {
          return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3);
        };
        lines << QStringLiteral("Ring knob direction %1 %2: %3,%4,%5")
                     .arg(m_command, key, rounded(way.X()), rounded(way.Y()), rounded(way.Z()));
      }
    }
    if (handle.manipulator.kind == Manipulator::Kind::Arrow || handle.manipulator.kind == Manipulator::Kind::Ring) {
      // Where it is in the design and its color, for UI tests (mitcad#1580,
      // mitcad#1581, mitcad#1583): an arrow's start and knob, a ring's
      // center.
      const Manipulator& m = handle.manipulator;
      const auto point = [](const gp_Pnt& p) {
        return QStringLiteral("%1,%2,%3").arg(worldNumber(p.X()), worldNumber(p.Y()), worldNumber(p.Z()));
      };
      const QString place =
          m.kind == Manipulator::Kind::Arrow
              ? QStringLiteral("origin %1, knob %2")
                    .arg(point(m.origin),
                         point(m.origin.Translated(gp_Vec(m.direction) * ((handle.value - m.base) * m.factor))))
              : QStringLiteral("center %1").arg(point(m.origin));
      lines << QStringLiteral("Handle world %1 %2: %3, color %4").arg(m_command, key, place, colorRoleName(m.color));
      if (m.kind == Manipulator::Kind::Arrow) {
        // Where its head is on the screen, for UI tests (mitcad#1707:
        // Free Move's beyond the rings).
        const QPoint head = mapTo(window(), drawn.tip.toPoint());
        lines << QStringLiteral("Arrow head %1 %2 at %3,%4").arg(m_command, key).arg(head.x()).arg(head.y());
        // Its knob and where it starts (mitcad#2508: an arrow kept clear
        // of its origin, Manipulator::clearOfOrigin).
        const QPoint knob = mapTo(window(), drawn.handle.toPoint());
        const QPoint start = mapTo(window(), drawn.origin.toPoint());
        lines << QStringLiteral("Arrow knob %1 %2 at %3,%4").arg(m_command, key).arg(knob.x()).arg(knob.y());
        lines << QStringLiteral("Arrow start %1 %2 at %3,%4").arg(m_command, key).arg(start.x()).arg(start.y());
      }
      if (seenEdgeOn(m)) {
        // Seen edge-on (mitcad#1707): a ring yields to the arrows, a large
        // arrow takes no press.
        lines << QStringLiteral("Handle seen edge-on %1 %2: %3")
                     .arg(m_command, key,
                          m.kind == Manipulator::Kind::Ring ? QStringLiteral("no press within an arrow's reach")
                                                            : QStringLiteral("no press"));
      }
    }
    if (index < m_boxes.size() && !m_boxes[index].isEmpty()) {
      // Where a click edits the value (mitcad#656).
      const QPoint box = mapTo(window(), m_boxes[index].center().toPoint());
      lines << QStringLiteral("Value box %1 %2 at %3,%4: %5")
                   .arg(m_command, handle.key)
                   .arg(box.x())
                   .arg(box.y())
                   .arg(handle.text);
      if (m_boxesOverMarks[index]) {
        // No room beside them (mitcad#7196), for UI tests.
        lines << QStringLiteral("Value box %1 %2 lies over a dot or its label").arg(m_command, handle.key);
      }
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : lines) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
