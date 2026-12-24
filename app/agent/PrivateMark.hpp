// SPDX-License-Identifier: MIT
#pragma once

// The mark that keeps a window or a widget from agents (mitcad#5776): out
// of every picture an agent gets (ui_screenshot, the chat's View), out of
// what ui_dialog, ui_click and ui_type tell of it, and out of the lines
// ui_log gives of what is typed in it. The review, the instructions, and the
// comments' texts and images carry it. Header only, so that a framework
// file needs no more of agent/ than this.

#include <QLabel>
#include <QVariant>
#include <QWidget>

namespace mitcad {
namespace agent {

inline constexpr const char* kPrivateFromAgents = "mitcadPrivateFromAgents";
// The text a tooltip's window was marked with
// (markToolTipPrivateFromAgents, AgentContent.hpp).
inline constexpr const char* kPrivateToolTip = "mitcadPrivateToolTip";

// Marks `widget`, and so its children and the dialogs over it.
inline void markPrivateFromAgents(QWidget* widget) {
  if (widget != nullptr) {
    widget->setProperty(kPrivateFromAgents, true);
  }
}

// Whether `widget` or one of its parents is so marked. A dialog's parent
// counts too: a dialog opened over a marked widget is kept from agents as
// that widget is. A tooltip marked for its text: whether it still shows it.
inline bool privateFromAgents(const QWidget* widget) {
  // A tooltip once marked: by what it shows now. Its parent is the widget it
  // was first shown for, whatever it was shown for since.
  if (const auto* label = qobject_cast<const QLabel*>(widget); label != nullptr) {
    if (const QVariant marked = label->property(kPrivateToolTip); marked.isValid()) {
      return label->text() == marked.toString();
    }
  }
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    if (at->property(kPrivateFromAgents).toBool()) {
      return true;
    }
  }
  return false;
}

} // namespace agent
} // namespace mitcad
