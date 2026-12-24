// SPDX-License-Identifier: MIT
#pragma once

#include <QAbstractButton>
#include <QContextMenuEvent>
#include <QEvent>

namespace mitcad {

// The right-click menu of a disabled toolbar button (mitcad#6386). Qt's
// disabled button takes a context-menu event and does nothing with it, so
// customContextMenuRequested never comes and the toolbar's entries (Reset
// This Group, Remove from Toolbar, ...) were out of reach while the button's
// command was unavailable. A button class calls this first in its event():
// true when `event` asked a disabled button with a menu of its own
// (Qt::CustomContextMenu) for it, which is then asked for as an enabled
// button's is. Every other event, a left click among them, stays Qt's, so
// the command stays unavailable.
inline bool requestDisabledButtonMenu(QAbstractButton* button, QEvent* event) {
  if (event->type() != QEvent::ContextMenu || button->isEnabled() ||
      button->contextMenuPolicy() != Qt::CustomContextMenu) {
    return false;
  }
  auto* asked = static_cast<QContextMenuEvent*>(event);
  asked->accept();
  emit button->customContextMenuRequested(asked->pos());
  return true;
}

} // namespace mitcad
