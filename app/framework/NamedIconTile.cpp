// SPDX-License-Identifier: MIT
#include "NamedIconTile.hpp"

#include <algorithm>
#include <utility>

#include <QEvent>
#include <QFontMetrics>
#include <QIcon>
#include <QKeyEvent>
#include <QPainter>
#include <QPalette>

#include "Icons.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

constexpr int kIcon = 24;
constexpr int kPad = 4; // round the icon and the name
constexpr int kGap = 2; // between them
constexpr int kLeastWidth = 56;

} // namespace

NamedIconTile::NamedIconTile(const QString& icon, const QString& name, const QStringList& names,
                             std::function<void(int by)> step, QWidget* parent)
    : QToolButton(parent), m_icon(icon), m_names(names), m_step(std::move(step)) {
  // A persistent outline identifies its selectable content; it is not a tool
  // button's bezel (the UI style audits).
  setProperty("commandChoiceTile", true);
  setText(name);
  setCheckable(true);
  setAutoRaise(true);
  setFocusPolicy(Qt::NoFocus);
  setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
}

QSize NamedIconTile::sizeHint() const {
  const QFontMetrics metrics = fontMetrics();
  int widest = 0;
  for (const QString& name : m_names) {
    widest = std::max(widest, metrics.horizontalAdvance(name));
  }
  const int icon = uiIconSize(kIcon);
  return {std::max({widest, icon, kLeastWidth - 2 * kPad}) + 2 * kPad,
          icon + kGap + metrics.height() + 2 * kPad};
}

bool NamedIconTile::event(QEvent* event) {
  switch (event->type()) {
  case QEvent::HoverEnter:
  case QEvent::HoverLeave:
  case QEvent::FocusIn:
  case QEvent::FocusOut:
  case QEvent::PaletteChange:
    update();
    break;
  case QEvent::FontChange:
  case QEvent::StyleChange:
    updateGeometry();
    break;
  default:
    break;
  }
  return QToolButton::event(event);
}

void NamedIconTile::keyPressEvent(QKeyEvent* event) {
  const Qt::KeyboardModifiers held = event->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
  if (held == Qt::KeyboardModifiers() && m_step) {
    const bool rightToLeft = layoutDirection() == Qt::RightToLeft;
    int by = 0;
    switch (event->key()) {
    case Qt::Key_Up:
      by = -1;
      break;
    case Qt::Key_Down:
      by = 1;
      break;
    case Qt::Key_Left:
      by = rightToLeft ? 1 : -1;
      break;
    case Qt::Key_Right:
      by = rightToLeft ? -1 : 1;
      break;
    default:
      break;
    }
    if (by != 0) {
      event->accept();
      m_step(by);
      return;
    }
  }
  if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
    event->ignore(); // the panel's OK
    return;
  }
  QToolButton::keyPressEvent(event);
}

void NamedIconTile::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const bool enabled = isEnabled();
  const bool on = isChecked();
  const QColor accent = accentColor(palette());
  QColor fill = Qt::transparent;
  if (enabled && (on || underMouse() || isDown())) {
    fill = themeColor(ColorRole::HoverFill, palette());
  }
  qreal outline = on ? 1.5 : 1.0;
  if (hasFocus()) {
    outline += 1.0;
  }
  // The tile that is chosen but cannot be (nothing left to choose) keeps a
  // plain line: dimmed as the others.
  const QColor border = enabled && (on || hasFocus()) ? accent : themeColor(ColorRole::Line, palette());
  const qreal inset = outline / 2;
  painter.setPen(QPen(border, outline));
  painter.setBrush(fill);
  painter.drawRoundedRect(QRectF(rect()).adjusted(inset, inset, -inset, -inset), kControlRadius, kControlRadius);
  const int icon = uiIconSize(kIcon);
  themeIcon(m_icon).paint(&painter, QRect((width() - icon) / 2, kPad, icon, icon), Qt::AlignCenter,
                          enabled ? QIcon::Normal : QIcon::Disabled);
  painter.setPen(enabled ? themeColor(ColorRole::Text, palette())
                         : palette().color(QPalette::Disabled, QPalette::WindowText));
  painter.setFont(font());
  painter.drawText(QRect(0, kPad + icon + kGap, width(), fontMetrics().height()), Qt::AlignCenter, text());
}

} // namespace mitcad
