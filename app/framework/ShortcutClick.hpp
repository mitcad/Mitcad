// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QObject>
#include <QPointer>
#include <QString>

class QAction;
class QEvent;
class QMouseEvent;
class QWidget;

namespace mitcad {

// Ctrl-click (Command-click on macOS, Qt's ControlModifier there) on a
// command's toolbar button or menu row: Keyboard Shortcuts at that command
// instead of the command itself (mitcad#7828, GitHub mitcad/Mitcad#2076,
// app/command-notes/keyboard-shortcuts-open.md). An application event filter,
// so that one rule holds for the toolbar, the quick-access group, the
// navigation bar, the sketch palette, the menu bar and the context menus,
// for a command that is off too (Qt gives a disabled button's clicks to the
// application's filters). The click is kept from the button and the menu:
// neither runs the command nor stays pressed. The system's own menu bar on
// macOS sends no Qt events; its clicks come by mac::takeCommandMenuClick().
//
// Not taken: a button or a row that is no command (a submenu, a selection
// filter), and a split button's arrow, which opens its menu.
class ShortcutClick : public QObject {
  Q_OBJECT

public:
  struct Hooks {
    // The command an action runs, empty for one that is not a command of
    // these hooks' window.
    std::function<QString(const QAction*)> commandOf;
    // Keyboard Shortcuts at the command, asked once the click is over and
    // the open menus have closed.
    std::function<void(const QString& id)> edit;
  };

  ShortcutClick(Hooks hooks, QObject* parent);

  // Watches the application's clicks.
  void install();

  // An event the application delivers (eventFilter): true when it is part of
  // such a click. Public for the unit test.
  bool handle(QObject* watched, QEvent* event);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // The command under a click on `widget`, empty for none.
  QString commandAt(QWidget* widget, const QMouseEvent& event) const;

  Hooks m_hooks;
  QPointer<QWidget> m_pressed; // where a press was taken, until its release
  QString m_command;           // of that press
};

// The width at a tool button's right edge that opens its menu, as a property
// of a button that draws its own (RibbonButton).
extern const char* const kMenuArrowWidthProperty;

} // namespace mitcad
