// SPDX-License-Identifier: MIT
#include "CardSecondPress.hpp"

#include <utility>

#include <QApplication>
#include <QCoreApplication>
#include <QEvent>
#include <QMouseEvent>
#include <QWidget>
#include <QtLogging>

#include "GlassCard.hpp"

namespace mitcad {

namespace {

// The card `widget` is or lies in, over the window `view` is in.
bool onCardOver(const QWidget* widget, const QWidget* view) {
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    if (qobject_cast<const GlassCard*>(at) != nullptr) {
      return GlassCard::hostWindow(at) == view->window();
    }
    if (at->isWindow()) {
      return false;
    }
  }
  return false;
}

} // namespace

CardSecondPress::CardSecondPress(QWidget* view, QObject* parent) : QObject(parent), m_view(view) {
  if (QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->installEventFilter(this);
  }
}

bool CardSecondPress::eventFilter(QObject* watched, QEvent* event) {
  const QEvent::Type type = event->type();
  if ((type != QEvent::MouseButtonPress && type != QEvent::MouseButtonDblClick && type != QEvent::MouseMove &&
       type != QEvent::MouseButtonRelease) ||
      m_passing || m_view.isNull() || !watched->isWidgetType()) {
    return false;
  }
  auto* widget = static_cast<QWidget*>(watched);
  auto* mouse = static_cast<QMouseEvent*>(event);
  if (m_held) {
    const bool pressing = type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick;
    if (!pressing && widget != m_view && (type == QEvent::MouseButtonRelease || mouse->buttons() != Qt::NoButton)) {
      m_held = mouse->buttons() != Qt::NoButton;
      pass(mouse);
      return true;
    }
    m_held = false; // its release went elsewhere
  }
  if (type == QEvent::MouseButtonPress) {
    if (widget == m_view && mouse->button() == Qt::LeftButton) {
      m_press = mouse->globalPosition();
    } else if (!widget->isAncestorOf(m_view)) {
      // (What the view leaves goes on to its parents: the same press.)
      m_press.reset();
    }
    return false;
  }
  if (type != QEvent::MouseButtonDblClick) {
    return false;
  }
  const std::optional<QPointF> first = std::exchange(m_press, std::nullopt);
  if (!first || widget == m_view || mouse->button() != Qt::LeftButton ||
      (mouse->globalPosition() - *first).manhattanLength() > QApplication::startDragDistance() ||
      !onCardOver(widget, m_view)) {
    return false;
  }
  qDebug("Double-click in the view: its second press taken from a card that came under the pointer");
  m_held = true;
  // The keys as after any click in the view: the press gave them to the card.
  m_view->setFocus(Qt::MouseFocusReason);
  pass(mouse);
  return true;
}

void CardSecondPress::pass(QMouseEvent* event) {
  const QPointF global = event->globalPosition();
  QMouseEvent copy(event->type(), m_view->mapFromGlobal(global), m_view->window()->mapFromGlobal(global), global,
                   event->button(), event->buttons(), event->modifiers(), event->pointingDevice());
  copy.setTimestamp(event->timestamp());
  event->accept(); // not on to the card's parents
  const QPointer<CardSecondPress> self(this);
  m_passing = true;
  QCoreApplication::sendEvent(m_view, &copy);
  if (self) {
    m_passing = false;
  }
}

} // namespace mitcad
