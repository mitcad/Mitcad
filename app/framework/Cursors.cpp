// SPDX-License-Identifier: MIT
#include "Cursors.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <vector>

#include <QColor>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QLineF>
#include <QPaintDevice>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPointF>
#include <QRectF>
#include <QSettings>
#include <QtGlobal>

#include "Icons.hpp"
#include "Theme.hpp"
#include "view/PlaneAndConstructionColors.hpp"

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
  int constructionOffset = 24; // the construction badge's left from the centre line
  int size = 0;
};

Metrics metrics(qreal unit, bool construction = false) {
  Metrics m;
  m.line = std::max(1, static_cast<int>(std::floor(unit)));
  m.gap = qRound(2.0 * unit);
  m.arm = qRound(9.0 * unit);
  m.centre = m.arm + m.line; // the left arm's halo starts at 0
  m.badgeOffset = qRound(10.0 * unit);
  m.badgeSize = qRound(12.0 * unit);
  m.constructionOffset = m.badgeOffset + m.badgeSize + qRound(2.0 * unit);
  m.size = std::max(m.centre + m.line + m.arm + m.line, m.centre + m.badgeOffset + m.badgeSize);
  if (construction) {
    m.size = std::max(m.size, m.centre + m.constructionOffset + m.badgeSize);
  }
  return m;
}

// The construction badge's plate (mitcad#3652): beside the tool's badge.
QRect constructionRect(const Metrics& m) {
  return QRect(m.centre + m.constructionOffset, m.centre + m.badgeOffset, m.badgeSize, m.badgeSize);
}

// The construction badge: an opaque white plate in a dark outline, and on
// it construction geometry's mark, a diagonal broken in the middle, in
// the construction orange on a dark rim (the Construction command's icon,
// drawn so that its edge reads at 3:1 and more on the plate).
void paintConstructionBadge(QPainter& painter, const Metrics& m, qreal unit) {
  const QRectF plate(constructionRect(m));
  const qreal outline = m.line;
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(kArm, outline));
  painter.setBrush(opaqueHalo());
  painter.drawRoundedRect(plate.adjusted(outline / 2.0, outline / 2.0, -outline / 2.0, -outline / 2.0), 2.0 * unit,
                          2.0 * unit);
  const qreal inset = 2.5 * unit;
  const QPointF from(plate.left() + inset, plate.bottom() - inset);
  const QPointF to(plate.right() - inset, plate.top() + inset);
  const QPointF along = to - from;
  // Two dashes and a gap between them, 3 px wide at the standard size.
  const QLineF dashes[] = {QLineF(from, from + along * 0.35), QLineF(from + along * 0.65, to)};
  const qreal width = 3.0 * unit;
  // The dark rim on each side of the orange core, never under one device
  // pixel: a thinner rim on the diagonal only tints its antialiased pixels
  // and no longer reads against the plate or the orange at ratio 1.
  const qreal rim = std::max(1.0, 0.7 * unit);
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(kArm, width, Qt::SolidLine, Qt::FlatCap));
  for (const QLineF& dash : dashes) {
    painter.drawLine(dash);
  }
  painter.setPen(QPen(constructionCurveColor(), width - 2.0 * rim, Qt::SolidLine, Qt::FlatCap));
  for (const QLineF& dash : dashes) {
    painter.drawLine(dash);
  }
  painter.restore();
}

// The tool's icon `toolIcon` on a light plate (the badge of Metrics): in
// the light theme's colours, also on a dark palette; nothing for an empty
// or unknown name. False when nothing was drawn.
bool paintToolBadge(QPainter& painter, const Metrics& m, qreal unit, const QString& toolIcon) {
  const QIcon icon = themeIcon(toolIcon, IconBackdrop::Light);
  if (icon.isNull()) {
    return false;
  }
  const QRect badge(m.centre + m.badgeOffset, m.centre + m.badgeOffset, m.badgeSize, m.badgeSize);
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(Qt::NoPen);
  painter.setBrush(kHalo);
  painter.drawRoundedRect(QRectF(badge), 2.0 * unit, 2.0 * unit);
  painter.drawPixmap(badge, icon.pixmap(badge.size(), 1.0));
  painter.restore();
  return true;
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

PrecisionCursorLayout precisionCursorLayout(qreal dpr, qreal scale, bool construction) {
  const Metrics m = metrics(unitOf(dpr, scale), construction);
  PrecisionCursorLayout layout;
  layout.gap = gapRect(m);
  const int reach = m.arm + m.line;
  layout.arms = QRect(m.centre - reach, m.centre - reach, 2 * reach + m.line, 2 * reach + m.line);
  layout.badge = QRect(m.centre + m.badgeOffset, m.centre + m.badgeOffset, m.badgeSize, m.badgeSize);
  const int hot = qRound(m.centre / std::max(dpr, 0.5));
  layout.hotSpot = QPoint(hot, hot);
  layout.size = m.size;
  if (construction) {
    layout.construction = constructionRect(m);
  }
  return layout;
}

QPixmap precisionCursorPixmap(const QString& toolIcon, qreal dpr, bool snapping, qreal scale, bool highContrast,
                              bool construction) {
  const qreal unit = unitOf(dpr, scale);
  const Metrics m = metrics(unit, construction);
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
  // The tool's icon on a light plate, below and right of the cross.
  paintToolBadge(painter, m, unit, toolIcon);
  if (construction) {
    paintConstructionBadge(painter, m, unit);
  }
  painter.end();
  QPixmap pixmap = QPixmap::fromImage(image);
  pixmap.setDevicePixelRatio(std::max(dpr, 0.5));
  return pixmap;
}

QCursor precisionCursor(const QString& toolIcon, qreal dpr, bool snapping, bool highContrast, bool construction) {
  static const qreal scale = pointerScale();
  static QHash<QString, QCursor> cache;
  const QString key = QStringLiteral("%1|%2|%3|%4|%5")
                          .arg(toolIcon)
                          .arg(dpr)
                          .arg(snapping ? 1 : 0)
                          .arg(highContrast ? 1 : 0)
                          .arg(construction ? constructionCurveColor().name() : QStringLiteral("0"));
  const auto cached = cache.constFind(key);
  if (cached != cache.cend()) {
    return cached.value();
  }
  const PrecisionCursorLayout layout = precisionCursorLayout(dpr, scale, construction);
  const QCursor cursor(precisionCursorPixmap(toolIcon, dpr, snapping, scale, highContrast, construction),
                       layout.hotSpot.x(), layout.hotSpot.y());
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

namespace {

// The sketch pen (mitcad#3609) in logical pixels of the standard size,
// along its axis from the tip (up and to the right, at 45 degrees) and
// across it: the lead at the tip, the sharpened wood to the body, the body
// to its flat back end, a band across it near that end (as the sketch
// pencil icon's, app/icons/sketch.svg).
constexpr qreal kPenLead = 2.2;
constexpr qreal kPenCone = 5.5;
constexpr qreal kPenBand = 15.5;
constexpr qreal kPenLength = 18.5;
constexpr qreal kPenHalfWidth = 2.4;
constexpr int kPenInset = 2;  // the tip from the picture's bottom left corner
constexpr int kPenSize = 24;  // the picture's side
constexpr qreal kPenOutline = 1.0;
constexpr qreal kPenHalo = 1.0;             // beyond the outline
constexpr qreal kPenHaloHighContrast = 1.5; // the high-contrast arrow's

// The pen's body: the sketch pencil's violet, its light value on any
// background (the outline and the halo carry the contrast).
QColor penBody() {
  QColor violet = iconRoleColour(IconRole::SketchAccent, false, true);
  violet.setAlpha(255);
  return violet;
}

} // namespace

SketchPenLayout sketchPenLayout(qreal dpr, qreal scale) {
  const qreal factor = std::clamp(scale, 1.0, 2.0);
  SketchPenLayout layout;
  const int side = qRound(kPenSize * factor); // in logical pixels
  const int inset = qRound(kPenInset * factor);
  layout.hotSpot = QPoint(inset, side - 1 - inset);
  layout.size = qRound(kPenSize * factor * std::max(dpr, 0.5));
  return layout;
}

QPixmap sketchPenPixmap(qreal dpr, qreal scale, bool highContrast) {
  const qreal ratio = std::max(dpr, 0.5);
  const qreal factor = std::clamp(scale, 1.0, 2.0);
  const SketchPenLayout layout = sketchPenLayout(dpr, scale);
  QImage image(layout.size, layout.size, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  // In logical pixels of the standard size; the tip in the middle of the
  // hot spot's device pixel, so that the pick point is the drawn tip.
  painter.scale(ratio * factor, ratio * factor);
  const QPointF tip((layout.hotSpot.x() + 0.5 / ratio) / factor, (layout.hotSpot.y() + 0.5 / ratio) / factor);
  const qreal s = std::sqrt(0.5);
  const auto at = [&tip, s](qreal along, qreal across) {
    // Along: up and to the right; across: down and to the right.
    return tip + QPointF(s * (along + across), s * (across - along));
  };
  const auto polygon = [](std::initializer_list<QPointF> corners) {
    QPainterPath path;
    bool first = true;
    for (const QPointF& corner : corners) {
      if (first) {
        path.moveTo(corner);
        first = false;
      } else {
        path.lineTo(corner);
      }
    }
    path.closeSubpath();
    return path;
  };
  const qreal w = kPenHalfWidth;
  const qreal lead = w * kPenLead / kPenCone;
  const QPainterPath outline =
      polygon({at(0.0, 0.0), at(kPenCone, -w), at(kPenLength, -w), at(kPenLength, w), at(kPenCone, w)});
  // The halo under the outline: white at 85 %, opaque and wider with the
  // high-contrast pointer.
  const QColor halo = highContrast ? opaqueHalo() : kHalo;
  const qreal haloWidth = highContrast ? kPenHaloHighContrast : kPenHalo;
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(halo, kPenOutline + 2.0 * haloWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.drawPath(outline);
  // The wood light, the body violet, the lead dark.
  painter.setPen(Qt::NoPen);
  painter.setBrush(opaqueHalo());
  painter.drawPath(polygon({at(0.0, 0.0), at(kPenCone, -w), at(kPenCone, w)}));
  painter.setBrush(penBody());
  painter.drawPath(polygon({at(kPenCone, -w), at(kPenLength, -w), at(kPenLength, w), at(kPenCone, w)}));
  painter.setBrush(kArm);
  painter.drawPath(polygon({at(0.0, 0.0), at(kPenLead, -lead), at(kPenLead, lead)}));
  // The dark outline, the wood's edge and the band over them.
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(kArm, kPenOutline, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.drawPath(outline);
  painter.drawLine(at(kPenCone, -w), at(kPenCone, w));
  painter.drawLine(at(kPenBand, -w), at(kPenBand, w));
  painter.end();
  QPixmap pixmap = QPixmap::fromImage(image);
  pixmap.setDevicePixelRatio(ratio);
  return pixmap;
}

QCursor sketchPenCursor(qreal dpr, bool highContrast) {
  static const qreal scale = pointerScale();
  static QHash<QString, QCursor> cache;
  const QString key = QStringLiteral("%1|%2").arg(dpr).arg(highContrast ? 1 : 0);
  const auto cached = cache.constFind(key);
  if (cached != cache.cend()) {
    return cached.value();
  }
  const SketchPenLayout layout = sketchPenLayout(dpr, scale);
  const QCursor cursor(sketchPenPixmap(dpr, scale, highContrast), layout.hotSpot.x(), layout.hotSpot.y());
  cache.insert(key, cursor);
  return cursor;
}

QCursor viewCursor(const ViewCursorState& state, qreal dpr) {
  if (state.sketchInput) {
    if (state.sketchCross) {
      return precisionCursor(state.toolIcon, dpr, state.snapping, state.highContrast, state.construction);
    }
    // Sketch precision cross off (mitcad#4442): the idle arrow; the sketch
    // overlay draws the badges beside it.
    return state.highContrast ? pointerArrowCursor(dpr) : QCursor(Qt::ArrowCursor);
  }
  if (state.hand != ViewHand::None) {
    return QCursor(state.hand == ViewHand::Closed ? Qt::ClosedHandCursor : Qt::OpenHandCursor);
  }
  if (state.drag) {
    return QCursor(Qt::SizeAllCursor);
  }
  if (state.sketchEditing && state.sketchPen) {
    return sketchPenCursor(dpr, state.highContrast);
  }
  return state.highContrast ? pointerArrowCursor(dpr) : QCursor(Qt::ArrowCursor);
}

PointerBadgeLayout pointerBadgeLayout(qreal scale, bool construction) {
  const qreal s = std::clamp(scale, 1.0, 2.0);
  const int size = qRound(12.0 * s);
  PointerBadgeLayout layout;
  // Above right of the tip: the arrow lies below it, the inferred glyph
  // above left, the value fields, the marks and the hover text below
  // right.
  layout.badge = QRect(qRound(12.0 * s), -qRound(18.0 * s), size, size);
  if (construction) {
    layout.construction = QRect(layout.badge.right() + 1 + qRound(2.0 * s), layout.badge.top(), size, size);
  }
  return layout;
}

QPixmap pointerBadgesPixmap(const QString& toolIcon, qreal dpr, qreal scale, bool construction) {
  const qreal unit = unitOf(dpr, scale);
  const Metrics m = metrics(unit, construction);
  const bool known = !themeIcon(toolIcon, IconBackdrop::Light).isNull();
  if (!known && !construction) {
    return QPixmap();
  }
  // The cross's badges cut out of its picture: the tool's at the left, the
  // construction badge right of it.
  const int width = construction ? m.constructionOffset - m.badgeOffset + m.badgeSize : m.badgeSize;
  QImage image(width, m.badgeSize, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  painter.translate(-(m.centre + m.badgeOffset), -(m.centre + m.badgeOffset));
  paintToolBadge(painter, m, unit, toolIcon);
  if (construction) {
    paintConstructionBadge(painter, m, unit);
  }
  painter.end();
  QPixmap pixmap = QPixmap::fromImage(image);
  pixmap.setDevicePixelRatio(std::max(dpr, 0.5));
  return pixmap;
}

void paintPointerBadges(QPainter& painter, const QPointF& hotSpot, const QString& toolIcon, bool construction) {
  static const qreal scale = pointerScale();
  static QHash<QString, QPixmap> cache;
  const qreal dpr = painter.device() != nullptr ? painter.device()->devicePixelRatioF() : 1.0;
  const QString key = QStringLiteral("%1|%2|%3")
                          .arg(toolIcon)
                          .arg(dpr)
                          .arg(construction ? constructionCurveColor().name() : QStringLiteral("0"));
  if (!cache.contains(key)) {
    cache.insert(key, pointerBadgesPixmap(toolIcon, dpr, scale, construction));
  }
  const QPixmap pixmap = cache.value(key);
  if (pixmap.isNull()) {
    return;
  }
  // On whole logical pixels, so that the picture is not resampled.
  const QPoint tip(qRound(hotSpot.x()), qRound(hotSpot.y()));
  painter.drawPixmap(tip + pointerBadgeLayout(scale, construction).badge.topLeft(), pixmap);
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
