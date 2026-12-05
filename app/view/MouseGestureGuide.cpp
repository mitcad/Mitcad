// SPDX-License-Identifier: MIT
#include "view/MouseGestureGuide.hpp"

#include <algorithm>
#include <cmath>

#include <QColor>
#include <QFontMetricsF>
#include <QPainter>
#include <QPen>

#include "framework/Theme.hpp"

namespace mitcad {

namespace {

constexpr double kPi = 3.14159265358979323846;
// A label's widest text before it is cut short, its padding and the room
// kept between the pointer and its label.
constexpr double kLabelWidth = 180.0;
constexpr double kPadding = 8.0;
constexpr double kBelowPointer = 22.0;
constexpr double kDot = 3.0;

QPointF unit(int direction) {
  const double angle = direction * kPi / 4.0;
  return {std::cos(angle), -std::sin(angle)}; // y down
}

} // namespace

MouseGestureGuide::MouseGestureGuide(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("mouseGestureGuide"));
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setAttribute(Qt::WA_NoSystemBackground); // as the view's other overlays (ManipulatorOverlay)
  setFocusPolicy(Qt::NoFocus);
  hide();
}

void MouseGestureGuide::showAt(const QPointF& origin, const QPointF& pointer, const Entries& entries,
                               std::optional<int> pointed, double reach) {
  m_origin = origin;
  m_pointer = pointer;
  m_entries = entries;
  m_pointed = pointed;
  m_reach = reach;
  if (parentWidget() != nullptr && geometry() != parentWidget()->rect()) {
    setGeometry(parentWidget()->rect());
  }
  if (const QString text = pointerText(); text != accessibleDescription()) {
    setAccessibleDescription(text); // what the release will run, for assistive tools
  }
  if (!isVisible()) {
    show();
    raise();
  }
  update();
}

void MouseGestureGuide::dismiss() {
  m_pointed.reset();
  hide();
}

QString MouseGestureGuide::pointerText() const {
  if (!m_pointed) {
    return {};
  }
  const Entry& entry = m_entries[std::size_t(*m_pointed)];
  if (entry.name.isEmpty()) {
    return {};
  }
  return entry.available ? entry.name : tr("%1 is not available now").arg(entry.name);
}

QRectF MouseGestureGuide::pointerLabelRect() const {
  const QString text = pointerText();
  if (text.isEmpty()) {
    return {};
  }
  const QFontMetricsF metrics(font());
  const double labelWidth = std::min(metrics.horizontalAdvance(text), kLabelWidth) + 2 * kPadding;
  const double labelHeight = metrics.height() + 6.0;
  QRectF box(m_pointer.x() - labelWidth / 2.0, m_pointer.y() + kBelowPointer, labelWidth, labelHeight);
  // Inside the view: above the pointer near its bottom edge.
  if (box.bottom() > double(height()) && m_pointer.y() - kBelowPointer - labelHeight >= 0.0) {
    box.moveBottom(m_pointer.y() - kBelowPointer);
  }
  box.moveLeft(std::clamp(box.left(), 0.0, std::max(0.0, double(width()) - labelWidth)));
  return box;
}

QRectF MouseGestureGuide::pillFor(const QString& text, const QPointF& anchor, int direction) const {
  const QFontMetricsF metrics(font());
  const double pillWidth = std::min(metrics.horizontalAdvance(text), kLabelWidth) + 2 * kPadding;
  const double pillHeight = metrics.height() + 6.0;
  const QPointF way = unit(direction);
  QRectF box(0, 0, pillWidth, pillHeight);
  // Away from the press: to the right of a direction to the right, to the
  // left of one to the left, centered above and below, where its edge
  // touches the ring.
  if (way.x() > 0.3) {
    box.moveLeft(anchor.x() - kPadding);
  } else if (way.x() < -0.3) {
    box.moveRight(anchor.x() + kPadding);
  } else {
    box.moveLeft(anchor.x() - pillWidth / 2.0);
  }
  if (way.y() < -0.9) {
    box.moveBottom(anchor.y() + kDot);
  } else if (way.y() > 0.9) {
    box.moveTop(anchor.y() - kDot);
  } else {
    box.moveTop(anchor.y() - pillHeight / 2.0);
  }
  return box;
}

QRectF MouseGestureGuide::entryRect(int direction) const {
  if (direction < 0 || direction >= kMouseGestureDirections) {
    return {};
  }
  const QPointF anchor = m_origin + unit(direction) * kRing;
  const Entry& entry = m_entries[std::size_t(direction)];
  if (entry.name.isEmpty()) {
    return {anchor.x() - kDot, anchor.y() - kDot, 2 * kDot, 2 * kDot};
  }
  return pillFor(entry.name, anchor, direction);
}

void MouseGestureGuide::paintPill(QPainter& painter, const QRectF& box, const QString& text, bool lit,
                                  bool dim) const {
  // As the view's hint pill (ManipulatorOverlay): the boxes' ink, white
  // text; the direction pointed at in the selection's blue.
  QColor fill = lit ? viewColor(ColorRole::Select, false) : viewColor(ColorRole::ViewInk, false);
  fill.setAlpha(lit ? 235 : 215);
  painter.save();
  if (dim) {
    painter.setOpacity(kStateDimOpacity); // a command not available now
  }
  painter.setPen(Qt::NoPen);
  painter.setBrush(fill);
  painter.drawRoundedRect(box, box.height() / 2.0, box.height() / 2.0);
  painter.setPen(QColor(Qt::white));
  const QRectF inside = box.adjusted(kPadding, 0, -kPadding, 0);
  painter.drawText(inside, Qt::AlignCenter,
                   painter.fontMetrics().elidedText(text, Qt::ElideRight, int(std::ceil(inside.width()))));
  painter.restore();
}

void MouseGestureGuide::paintEvent(QPaintEvent*) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setFont(font());
  QColor ink = viewColor(ColorRole::ViewInk, false);
  const QColor select = viewColor(ColorRole::Select, false);
  // The press: the circle within which a release runs nothing.
  ink.setAlpha(150);
  painter.setPen(QPen(ink, 1.5));
  painter.setBrush(Qt::NoBrush);
  painter.drawEllipse(m_origin, m_reach, m_reach);
  // From the press to the pointer.
  painter.setPen(QPen(m_pointed ? select : ink, 2.0, Qt::SolidLine, Qt::RoundCap));
  painter.drawLine(m_origin, m_pointer);
  // The directions.
  for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
    const Entry& entry = m_entries[std::size_t(direction)];
    const bool lit = m_pointed && *m_pointed == direction;
    const QRectF box = entryRect(direction);
    if (entry.name.isEmpty()) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(lit ? select : ink);
      painter.drawEllipse(box.center(), lit ? kDot + 1.0 : kDot, lit ? kDot + 1.0 : kDot);
      continue;
    }
    paintPill(painter, box, entry.name, lit && entry.available, !entry.available);
  }
  // Under the pointer: what the release will run, or in words that the
  // command pointed at does not run now (not dimmed: it is read).
  const QRectF label = pointerLabelRect();
  if (!label.isEmpty()) {
    const Entry& entry = m_entries[std::size_t(*m_pointed)];
    paintPill(painter, label, pointerText(), entry.available, false);
  }
}

} // namespace mitcad
