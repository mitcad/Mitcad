// SPDX-License-Identifier: MIT
#include "Cursors.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

#include <QColor>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QSettings>
#include <QtGlobal>

#include "Icons.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

const QColor kArm(0x1b, 0x1e, 0x23);
const QColor kHalo(255, 255, 255, 217); // white at 85 %

// The high-contrast pointer's halo: the halo's white, opaque.
QColor opaqueHalo() {
  QColor halo = kHalo;
  halo.setAlpha(255);
  return halo;
}

// Its color accent: the accent's light value, the same on every view
// background (the dark outline and the white halo carry the contrast).
QColor pointerAccent() { return themeColor(ColorRole::Action, false); }

// The parts in device pixels, at `unit` device pixels per logical pixel of
// the standard size. Lengths along an arm count from the centre line.
struct Metrics {
  int line = 1;   // width of the arms and of their halo
  int gap = 2;    // empty pixels between the centre line and an arm's halo
  int arm = 9;    // the far end of an arm
  int centre = 0; // the first pixel of the centre line, in x and in y
  int badgeOffset = 10;
  int badgeSize = 12;
  int size = 0;
};

Metrics metrics(qreal unit) {
  Metrics m;
  m.line = std::max(1, static_cast<int>(std::floor(unit)));
  m.gap = qRound(2.0 * unit);
  m.arm = qRound(9.0 * unit);
  m.centre = m.arm + m.line; // the left arm's halo starts at 0
  m.badgeOffset = qRound(10.0 * unit);
  m.badgeSize = qRound(12.0 * unit);
  m.size = std::max(m.centre + m.line + m.arm + m.line, m.centre + m.badgeOffset + m.badgeSize);
  return m;
}

qreal unitOf(qreal dpr, qreal scale) { return std::max(dpr, 0.5) * std::clamp(scale, 1.0, 2.0); }

// The dark parts of the four arms.
std::vector<QRect> armRects(const Metrics& m) {
  const int c = m.centre;
  const int length = m.arm - m.gap - m.line;
  const int inner = m.gap + m.line + 1; // the first dark pixel from the centre line
  return {
      QRect(c - m.arm, c, length, m.line),              // left
      QRect(c + m.line - 1 + inner, c, length, m.line), // right
      QRect(c, c - m.arm, m.line, length),              // up
      QRect(c, c + m.line - 1 + inner, m.line, length), // down
  };
}

// The gap: the centre line and `gap` pixels around it.
QRect gapRect(const Metrics& m) {
  return QRect(m.centre - m.gap, m.centre - m.gap, m.line + 2 * m.gap, m.line + 2 * m.gap);
}

// A frame `width` pixels wide inside `outer`.
void fillFrame(QPainter& painter, const QRect& outer, int width, const QColor& color) {
  painter.fillRect(QRect(outer.left(), outer.top(), outer.width(), width), color);
  painter.fillRect(QRect(outer.left(), outer.bottom() - width + 1, outer.width(), width), color);
  painter.fillRect(QRect(outer.left(), outer.top(), width, outer.height()), color);
  painter.fillRect(QRect(outer.right() - width + 1, outer.top(), width, outer.height()), color);
}

} // namespace

PrecisionCursorLayout precisionCursorLayout(qreal dpr, qreal scale) {
  const Metrics m = metrics(unitOf(dpr, scale));
  PrecisionCursorLayout layout;
  layout.gap = gapRect(m);
  const int reach = m.arm + m.line;
  layout.arms = QRect(m.centre - reach, m.centre - reach, 2 * reach + m.line, 2 * reach + m.line);
  layout.badge = QRect(m.centre + m.badgeOffset, m.centre + m.badgeOffset, m.badgeSize, m.badgeSize);
  const int hot = qRound(m.centre / std::max(dpr, 0.5));
  layout.hotSpot = QPoint(hot, hot);
  layout.size = m.size;
  return layout;
}

QPixmap precisionCursorPixmap(const QString& toolIcon, qreal dpr, bool snapping, qreal scale, bool highContrast) {
  const qreal unit = unitOf(dpr, scale);
  const Metrics m = metrics(unit);
  QImage image(m.size, m.size, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  // Whole device pixels: halos first, the dark lines over them.
  const std::vector<QRect> arms = armRects(m);
  if (highContrast) {
    // Each arm one layer wider on both sides, in its own length: the
    // white halo, the dark rim inside it, the accent's core inside that
    // (one layer shorter at each end), so that the gap stays as it is.
    const int l = m.line;
    for (const QRect& arm : arms) {
      const bool across = arm.width() > arm.height(); // a left or right arm
      const QRect halo = across ? arm.adjusted(-l, -2 * l, l, 2 * l) : arm.adjusted(-2 * l, -l, 2 * l, l);
      painter.fillRect(halo, opaqueHalo());
    }
    for (const QRect& arm : arms) {
      const bool across = arm.width() > arm.height();
      painter.fillRect(across ? arm.adjusted(0, -l, 0, l) : arm.adjusted(-l, 0, l, 0), kArm);
      painter.fillRect(across ? arm.adjusted(l, 0, -l, 0) : arm.adjusted(0, l, 0, -l), pointerAccent());
    }
  } else {
    for (const QRect& arm : arms) {
      painter.fillRect(arm.adjusted(-m.line, -m.line, m.line, m.line), kHalo);
    }
  }
  const QRect square = gapRect(m);
  if (snapping) {
    // Hollow: the pick point inside stays visible.
    fillFrame(painter, square.adjusted(-m.line, -m.line, m.line, m.line), m.line, kHalo);
  }
  if (!highContrast) {
    for (const QRect& arm : arms) {
      painter.fillRect(arm, kArm);
    }
  }
  if (snapping) {
    fillFrame(painter, square, m.line, kArm);
  }
  // The tool's icon on a light plate, below and right of the cross: in the
  // light theme's colours, also on a dark palette.
  const QIcon icon = themeIcon(toolIcon, IconBackdrop::Light);
  if (!icon.isNull()) {
    const QRect badge(m.centre + m.badgeOffset, m.centre + m.badgeOffset, m.badgeSize, m.badgeSize);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(kHalo);
    painter.drawRoundedRect(QRectF(badge), 2.0 * unit, 2.0 * unit);
    painter.drawPixmap(badge, icon.pixmap(badge.size(), 1.0));
  }
  painter.end();
  QPixmap pixmap = QPixmap::fromImage(image);
  pixmap.setDevicePixelRatio(std::max(dpr, 0.5));
  return pixmap;
}

QCursor precisionCursor(const QString& toolIcon, qreal dpr, bool snapping, bool highContrast) {
  static const qreal scale = pointerScale();
  static QHash<QString, QCursor> cache;
  const QString key =
      QStringLiteral("%1|%2|%3|%4").arg(toolIcon).arg(dpr).arg(snapping ? 1 : 0).arg(highContrast ? 1 : 0);
  const auto cached = cache.constFind(key);
  if (cached != cache.cend()) {
    return cached.value();
  }
  const PrecisionCursorLayout layout = precisionCursorLayout(dpr, scale);
  const QCursor cursor(precisionCursorPixmap(toolIcon, dpr, snapping, scale, highContrast), layout.hotSpot.x(),
                       layout.hotSpot.y());
  cache.insert(key, cursor);
  return cursor;
}

namespace {

// The arrow's corners in logical pixels of the standard size, from its
// tip: the left edge straight down, the left wing in to the tail, the
// tail down and right, back up to the right wing, and up the diagonal to
// the tip again.
constexpr qreal kArrow[][2] = {{0.0, 0.0}, {0.0, 15.0}, {3.5, 11.8}, {6.0, 17.5},
                               {8.3, 16.5}, {5.8, 10.8}, {10.5, 10.8}};
constexpr int kArrowInset = 2;  // the tip from the picture's top left corner
constexpr int kArrowSize = 24;  // the picture's side
constexpr qreal kArrowOutline = 1.0;
constexpr qreal kArrowHalo = 1.5; // beyond the outline

} // namespace

PointerArrowLayout pointerArrowLayout(qreal dpr, qreal scale) {
  const qreal factor = std::clamp(scale, 1.0, 2.0);
  PointerArrowLayout layout;
  const int hot = qRound(kArrowInset * factor);
  layout.hotSpot = QPoint(hot, hot);
  layout.size = qRound(kArrowSize * factor * std::max(dpr, 0.5));
  return layout;
}

QPixmap pointerArrowPixmap(qreal dpr, qreal scale) {
  const qreal ratio = std::max(dpr, 0.5);
  const qreal factor = std::clamp(scale, 1.0, 2.0);
  const PointerArrowLayout layout = pointerArrowLayout(dpr, scale);
  QImage image(layout.size, layout.size, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  // In logical pixels of the standard size; the tip in the middle of the
  // hot spot's pixel, so that the left edge's outline covers whole pixels.
  painter.scale(ratio * factor, ratio * factor);
  const qreal tip = kArrowInset + 0.5 / factor;
  QPainterPath arrow;
  arrow.moveTo(tip + kArrow[0][0], tip + kArrow[0][1]);
  for (const auto& corner : kArrow) {
    arrow.lineTo(tip + corner[0], tip + corner[1]);
  }
  arrow.closeSubpath();
  // The halo under the outline, the fill inside it.
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(opaqueHalo(), kArrowOutline + 2.0 * kArrowHalo, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.drawPath(arrow);
  painter.setBrush(pointerAccent());
  painter.setPen(QPen(kArm, kArrowOutline, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.drawPath(arrow);
  painter.end();
  QPixmap pixmap = QPixmap::fromImage(image);
  pixmap.setDevicePixelRatio(ratio);
  return pixmap;
}

QCursor pointerArrowCursor(qreal dpr) {
  static const qreal scale = pointerScale();
  static QHash<QString, QCursor> cache;
  const QString key = QString::number(dpr);
  const auto cached = cache.constFind(key);
  if (cached != cache.cend()) {
    return cached.value();
  }
  const PointerArrowLayout layout = pointerArrowLayout(dpr, scale);
  const QCursor cursor(pointerArrowPixmap(dpr, scale), layout.hotSpot.x(), layout.hotSpot.y());
  cache.insert(key, cursor);
  return cursor;
}

QCursor viewCursor(const ViewCursorState& state, qreal dpr) {
  if (state.sketchInput) {
    return precisionCursor(state.toolIcon, dpr, state.snapping, state.highContrast);
  }
  if (state.hand != ViewHand::None) {
    return QCursor(state.hand == ViewHand::Closed ? Qt::ClosedHandCursor : Qt::OpenHandCursor);
  }
  if (state.drag) {
    return QCursor(Qt::SizeAllCursor);
  }
  return state.highContrast ? pointerArrowCursor(dpr) : QCursor(Qt::ArrowCursor);
}

qreal pointerScale() {
#ifdef Q_OS_WIN
  // Settings > Accessibility > Mouse pointer: 32 is the standard size.
  const QSettings cursors(QStringLiteral("HKEY_CURRENT_USER\\Control Panel\\Cursors"), QSettings::NativeFormat);
  const qreal size = cursors.value(QStringLiteral("CursorBaseSize"), 32).toDouble();
  const qreal standard = 32.0;
#else
  // X cursor themes: 24 is the usual size (0 when not set).
  const qreal size = qEnvironmentVariableIntValue("XCURSOR_SIZE");
  const qreal standard = 24.0;
#endif
  return size > 0.0 ? std::clamp(size / standard, 1.0, 2.0) : 1.0;
}

} // namespace mitcad
