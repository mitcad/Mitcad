// SPDX-License-Identifier: MIT
#include "SubmenuKeeper.hpp"

#include <QAction>
#include <QActionEvent>
#include <QApplication>
#include <QEvent>
#include <QList>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QWidget>

namespace mitcad {

namespace {

// True when `global` is on an open menu (any visible top-level menu: the
// menu, its open submenus and the menu that opened it).
bool onAnOpenMenu(const QPoint& global) {
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (const QWidget* window : windows) {
    const auto* menu = qobject_cast<const QMenu*>(window);
    if (menu != nullptr && menu->isVisible() && menu->frameGeometry().contains(global)) {
      return true;
    }
  }
  return false;
}

// The watcher of one menu and its submenus.
class SubmenuKeeper : public QObject {
public:
  explicit SubmenuKeeper(QMenu& root) : QObject(&root) { watch(&root); }

  // `menu` and its submenus watched (each once).
  void watch(QMenu* menu) {
    if (menu == nullptr || m_menus.contains(menu)) {
      return;
    }
    m_menus.append(menu);
    menu->installEventFilter(this);
    const QList<QAction*> actions = menu->actions();
    for (const QAction* action : actions) {
      watch(action->menu());
    }
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    auto* menu = qobject_cast<QMenu*>(watched);
    if (menu == nullptr) {
      return false;
    }
    switch (event->type()) {
    case QEvent::ActionAdded:
      // A submenu added later (the ☰ menu is filled as it shows).
      if (const QAction* action = static_cast<QActionEvent*>(event)->action()) {
        watch(action->menu());
      }
      break;
    case QEvent::MouseMove:
      // The open submenu gets the pointer's moves (also those off every
      // menu) and passes those on the menu to it.
      m_pointer = static_cast<QMouseEvent*>(event)->globalPosition().toPoint();
      m_pointerSeen = true;
      break;
    case QEvent::Show:
      // A menu opened anew: no place of the pointer known yet.
      m_pointerSeen = false;
      break;
    case QEvent::Timer:
      return keepsSubmenu(*menu);
    default:
      break;
    }
    return false;
  }

private:
  // True when `menu`'s timer is kept from it: its current entry's submenu
  // is open and the pointer was last seen off every open menu. The timer
  // that closes the submenu then (Qt's, SH_Menu_SubMenuSloppyCloseTimeout)
  // would close it with the pointer outside; the menu's other timers have
  // nothing to do while its current entry's submenu is open and the
  // pointer is outside (the delayed opening of that open submenu).
  bool keepsSubmenu(const QMenu& menu) const {
    if (!m_pointerSeen) {
      return false;
    }
    const QAction* current = menu.activeAction();
    const QMenu* submenu = current != nullptr ? current->menu() : nullptr;
    if (submenu == nullptr || !submenu->isVisible()) {
      return false;
    }
    return !onAnOpenMenu(m_pointer);
  }

  QList<QPointer<QMenu>> m_menus;
  QPoint m_pointer;
  bool m_pointerSeen = false;
};

} // namespace

void keepSubmenusOpen(QMenu& menu) { new SubmenuKeeper(menu); }

} // namespace mitcad
