// SPDX-License-Identifier: MIT
#pragma once

// The mark that keeps a window or a widget from agents (mitcad#5776): out
// of every picture an agent gets (ui_screenshot, the chat's View), out of
// what ui_dialog, ui_click and ui_type tell of it, and out of the lines
// ui_log gives of what is typed in it. The review, the instructions, and the
// comments' texts and images carry it. Header only, so that a framework
// file needs no more of agent/ than this.
//
// And the mark of a control that is the user's alone to press
// (mitcad#7113): an agent sees it, as the user does, but ui_click and
// ui_type refuse it. Its action with its keys has the mark too: ui_type
// refuses those keys.

#include <QAction>
#include <QApplication>
#include <QKeyCombination>
#include <QKeySequence>
#include <QLabel>
#include <QList>
#include <QObject>
#include <QString>
#include <QVariant>
#include <QWidget>

namespace mitcad {
namespace agent {

inline constexpr const char* kPrivateFromAgents = "mitcadPrivateFromAgents";
// The text a tooltip's window was marked with
// (markToolTipPrivateFromAgents).
inline constexpr const char* kPrivateToolTip = "mitcadPrivateToolTip";

// Areas of a widget kept out of agents' pictures while the rest of it is
// shown (mitcad#8137: the pages of the Notebook on a drawing's sheet), as a
// list of QRect in the widget's own pixels, set as it paints them.
inline constexpr const char* kPrivateAreas = "mitcadPrivateAreas";

// Marks `widget`, and so its children and the dialogs over it.
inline void markPrivateFromAgents(QWidget* widget) {
  if (widget != nullptr) {
    widget->setProperty(kPrivateFromAgents, true);
  }
}

// The tooltip shown now has `text`, a comment's or another text not for
// agents (mitcad#6266): kept out of their pictures while it shows that.
// Called right after the tooltip is shown. Qt shows the next tooltip in the
// same window, so the mark holds for this text alone, and on Windows a
// tooltip's window has no parent that could be marked.
inline void markToolTipPrivateFromAgents(const QString& text) {
  if (text.isEmpty()) {
    return;
  }
  const QList<QWidget*> windows = QApplication::topLevelWidgets();
  for (QWidget* window : windows) {
    // Qt's tooltip window (a QTipLabel, not public API) is a QLabel.
    auto* label = qobject_cast<QLabel*>(window);
    if (label != nullptr && label->isVisible() && label->windowType() == Qt::ToolTip && label->text() == text) {
      label->setProperty(kPrivateToolTip, text);
    }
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

inline constexpr const char* kUserOnly = "mitcadUserOnly";

// Only the user presses `control`, a widget or an action: an agent's click
// on the widget, its keys while the widget has the keyboard, and the
// action's own keys are refused with `refusal` (a sentence).
inline void markUserOnly(QObject* control, const QString& refusal) {
  if (control != nullptr) {
    control->setProperty(kUserOnly, refusal);
  }
}

// Why an agent may not press `widget`: its own mark's words or those of the
// nearest parent marked; empty when it may.
inline QString userOnlyRefusal(const QWidget* widget) {
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    if (const QString refusal = at->property(kUserOnly).toString(); !refusal.isEmpty()) {
      return refusal;
    }
  }
  return {};
}

// Why an agent may not type `key` with `modifiers` in `window`: the words of
// a marked action of the window whose key it is; empty when it may. Asked
// before a key is posted, whatever would come of it there, and also while
// the action is off. Return and Enter are the same key here, and more
// modifiers than the action's do not make it another one.
inline QString userOnlyKeyRefusal(const QWidget* window, int key, Qt::KeyboardModifiers modifiers) {
  const auto plain = [](int code) { return code == Qt::Key_Enter ? static_cast<int>(Qt::Key_Return) : code; };
  const QList<QAction*> actions = window->actions();
  for (const QAction* action : actions) {
    const QString refusal = action->property(kUserOnly).toString();
    if (refusal.isEmpty()) {
      continue;
    }
    const QList<QKeySequence> shortcuts = action->shortcuts();
    for (const QKeySequence& shortcut : shortcuts) {
      if (shortcut.count() != 1) {
        continue;
      }
      const QKeyCombination own = shortcut[0];
      if (plain(own.key()) == plain(key) && (modifiers & own.keyboardModifiers()) == own.keyboardModifiers()) {
        return refusal;
      }
    }
  }
  return {};
}

} // namespace agent
} // namespace mitcad
