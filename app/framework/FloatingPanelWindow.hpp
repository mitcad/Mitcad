// SPDX-License-Identifier: MIT
#pragma once

// A floating panel of the Docked layout as a window the system can tile
// (mitcad#3259, GitHub mitcad/Mitcad#999; app/COMMANDS.md "Floating panels
// the system tiles"): the Browser and the Command panel.
//
// Qt makes a floating QDockWidget with a title bar widget of its own (the
// panels' PanelTitleBar, WindowStyle) a frameless tool window: the
// system's tiling (a half or a corner of a screen, maximize) and its
// resizing at the borders leave such a window out. Once the dock floats,
// and no drag of it out of its dock is under way, it becomes a normal
// window of the main window with the system's title bar and borders,
// maximizable and closable (no minimize button: a minimized panel would
// have nothing on the task bar to bring it back). Docked again it is Qt's
// as before. The panel's own title row stays inside it, with its Float
// button (back into the dock) and its Close button.
//
// Qt keeps the main window's shortcuts working while a floating tool
// window has the keys, not while a normal one has them: each time the
// panel's window is activated, the main window's actions whose window
// shortcuts work in the main window (the rule Qt applies for a tool window)
// are lent to the panel's window, the same actions; they are given back
// when the panel docks.

#include <QList>
#include <QObject>
#include <QPointer>
#include <Qt>

class QAction;
class QDockWidget;
class QEvent;
class QWidget;

namespace mitcad {

class FloatingPanelWindow final : public QObject {
public:
  // `dock` becomes a system window whenever it floats. Once per dock;
  // nothing for a null dock.
  static void install(QDockWidget* dock);

  // The window flags of a floating panel: a normal window with the
  // system's title bar and borders, maximizable, closable when `closable`.
  static Qt::WindowFlags windowFlags(bool closable);

  // Whether `dock` floats as a system window (windowFlags' kind).
  static bool isSystemWindow(const QDockWidget* dock);

  // The actions whose window shortcuts work while `root` (a top-level
  // window) is active: those of its shown, enabled widgets, and those of
  // the menus whose own action is among them (a menu bar's menus and their
  // submenus). Not those of the windows of their own inside it (a floating
  // dock, a context menu).
  static QList<QAction*> windowShortcuts(const QWidget* root);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  explicit FloatingPanelWindow(QDockWidget* dock);
  void schedule();
  void apply();
  void lendShortcuts();
  void returnShortcuts();

  QDockWidget* m_dock;
  bool m_pending = false;
  QList<QPointer<QAction>> m_lent;
};

} // namespace mitcad
