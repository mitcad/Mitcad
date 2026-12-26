// SPDX-License-Identifier: MIT
#pragma once

#include <QAction>
#include <QList>
#include <QMenu>
#include <QMenuBar>
#include <QObject>
#include <QShortcut>
#include <QWidget>

namespace mitcad {

// Shown as Qt's shortcuts count it: Qt takes a window's shortcut only from
// a widget that is shown, so a design in a hidden tab runs none. A menu bar
// the system shows (macOS) counts as shown while it belongs to a window.
inline bool shownForShortcuts(const QWidget* widget) {
  if (widget->isVisible()) {
    return true;
  }
  const auto* bar = qobject_cast<const QMenuBar*>(widget);
  return bar != nullptr && bar->isNativeMenuBar() && bar->parentWidget() != nullptr;
}

// An action is shown while one of the widgets that have it is. A closed
// menu passes its actions' keys on to where its own entry is (a menu bar, a
// button, another menu), while that entry is visible and enabled.
inline bool shownForShortcuts(const QAction* action) {
  const QList<QObject*> owners = action->associatedObjects();
  for (const QObject* owner : owners) {
    if (const auto* menu = qobject_cast<const QMenu*>(owner)) {
      const QAction* entry = menu->menuAction();
      if (entry->isVisible() && entry->isEnabled() && shownForShortcuts(entry)) {
        return true;
      }
    } else if (const auto* widget = qobject_cast<const QWidget*>(owner);
               widget != nullptr && shownForShortcuts(widget)) {
      return true;
    }
  }
  return false;
}

// A QShortcut is its parent widget's.
inline bool shownForShortcuts(const QShortcut* shortcut) {
  const auto* widget = qobject_cast<const QWidget*>(shortcut->parent());
  return widget != nullptr && shownForShortcuts(widget);
}

} // namespace mitcad
