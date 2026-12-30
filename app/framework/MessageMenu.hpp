// SPDX-License-Identifier: MIT
#pragma once

#include <optional>
#include <vector>

#include <QPoint>

#include "MessageLog.hpp"

class QWidget;

namespace mitcad {

// The context menu of a message (mitcad#7827): in the message band, on the
// Docked status line and in the message history. The messages are copies:
// the log may change while the menu is open.
struct MessageMenu {
  // Copy Message, and Copy File Path for one about a file; none over the
  // history's empty room.
  std::optional<MessageEntry> message;
  // Copy All Messages: those the history lists.
  std::vector<MessageEntry> all;
  // Show Whole Message, for a history row whose text does not fit, checked
  // while it is unfolded.
  bool foldable = false;
  bool whole = false;
  // The Copy key acts here: shown with Copy Message.
  bool copyKey = false;
};

// Shows it at the global position and copies what is chosen. Returns
// whether Show Whole Message was. `owner` may be gone afterwards. Logged
// `Message menu: <entries>`.
bool execMessageMenu(QWidget* owner, const QPoint& position, const MessageMenu& menu);

// The message's whole text to the clipboard (Copy Message and the history's
// Copy key), logged `Message copied: <n> characters`.
void copyMessage(const MessageEntry& entry);

} // namespace mitcad
