// SPDX-License-Identifier: MIT
#include "ShortcutClick.hpp"

#include <utility>

#include <QAction>
#include <QApplication>
#include <QEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QTimer>
#include <QToolButton>
#include <QVariant>
#include <QWidget>
#include <QtLogging>

namespace mitcad {

const char* const kMenuArrowWidthProperty = "mitcadMenuArrowWidth";

namespace {

// Ctrl alone: with Shift or Alt a click keeps what it meant.
bool asksForShortcut(const QMouseEvent& event) {
  return event.button() == Qt::LeftButton && (event.modifiers() & ~Qt::KeypadModifier) == Qt::ControlModifier;
}

// The menus open, a submenu before the one it is from.
void closeMenus() {
  for (int i = 0; i < 16; ++i) {
    QWidget* popup = QApplication::activePopupWidget();
    if (popup == nullptr) return;
    popup->close();
  }
}

} // namespace

ShortcutClick::ShortcutClick(Hooks hooks, QObject* parent) : QObject(parent), m_hooks(std::move(hooks)) {}

void ShortcutClick::install() {
  if (QCoreApplication* application = QCoreApplication::instance()) application->installEventFilter(this);
}

bool ShortcutClick::eventFilter(QObject* watched, QEvent* event) { return handle(watched, event); }

QString ShortcutClick::commandAt(QWidget* widget, const QMouseEvent& event) const {
  if (!m_hooks.commandOf) return QString();
  const QPoint at = event.position().toPoint();
  const QAction* action = nullptr;
  if (const auto* menu = qobject_cast<const QMenu*>(widget)) {
    action = menu->actionAt(at);
  } else if (const auto* button = qobject_cast<const QToolButton*>(widget)) {
    if (button->popupMode() == QToolButton::InstantPopup && button->menu() != nullptr) return QString();
    if (button->popupMode() == QToolButton::MenuButtonPopup &&
        at.x() >= button->width() - button->property(kMenuArrowWidthProperty).toInt()) {
      return QString();
    }
    action = button->defaultAction();
  }
  if (action == nullptr || action->isSeparator() || action->menu() != nullptr) return QString();
  return m_hooks.commandOf(action);
}

bool ShortcutClick::handle(QObject* watched, QEvent* event) {
  const QEvent::Type type = event->type();
  const bool press = type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick;
  if (!press && (type != QEvent::MouseButtonRelease || m_command.isEmpty())) return false;
  auto* widget = qobject_cast<QWidget*>(watched);
  if (widget == nullptr) return false;
  auto* mouse = static_cast<QMouseEvent*>(event);
  if (press) {
    // A press whose release never came (a window over it took it) is over.
    m_command.clear();
    if (!asksForShortcut(*mouse)) return false;
    m_command = commandAt(widget, *mouse);
    if (m_command.isEmpty()) return false;
    m_pressed = widget;
    mouse->accept();
    return true;
  }
  if (mouse->button() != Qt::LeftButton) return false;
  // Let go elsewhere, nothing opens, as a button does not run then. The key
  // may be up already.
  const QString command = std::exchange(m_command, QString());
  const bool same = widget == m_pressed && commandAt(widget, *mouse) == command;
  m_pressed.clear();
  mouse->accept();
  if (!same || !m_hooks.edit) return true;
  qDebug().noquote() << QStringLiteral("Ctrl-click on %1: Keyboard Shortcuts").arg(command);
  QTimer::singleShot(0, this, [this, command] {
    closeMenus();
    m_hooks.edit(command);
  });
  return true;
}

} // namespace mitcad
