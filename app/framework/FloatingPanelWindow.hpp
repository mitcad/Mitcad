// SPDX-License-Identifier: MIT
#pragma once

// A floating panel of the Docked layout as a window the system can tile
// (mitcad#3259, GitHub mitcad/Mitcad#999; app/COMMANDS.md "Floating panels
// the system tiles"): the Browser, the Command panel and the Timeline
// (mitcad#3663).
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
// A restored arrangement (DockState.hpp restoreDockState) makes a floating
// panel the system's window while it is hidden (prepare) and shows it
// once: the window manager is never handed the same window as a tool
// window and then as a normal one within a few milliseconds (mitcad#4334,
// GNOME on XWayland hid and placed such a panel again and again). Where the
// system moves a shown panel (below a top bar), the panel stays there: a
// Show of a panel that is the system's window already changes nothing.
//
// Qt keeps the main window's shortcuts working while a floating tool
// window has the keys, not while a normal one has them: each time the
// panel's window is activated, the main window's actions whose window
// shortcuts work in the main window (the rule Qt applies for a tool window)
// are lent to the panel's window, the same actions; they are given back
// when the panel docks.
//
// One task bar entry (mitcad#4326, GitHub mitcad/Mitcad#1488): the panel's
// window is owned by the main window's top-level window (its transient
// parent), set before each show of it, so that it has no task bar entry of
// its own and comes to the front with the main window. While the main
// window has no native window yet (a floating panel restored before the
// window shows), the panel stays Qt's tool window until it has one. On X11,
// where Qt marks only dialogs and tool windows as transient, the panel's
// window also gets WM_TRANSIENT_FOR and _NET_WM_STATE_SKIP_TASKBAR.
//
// A panel the system hid (mitcad#4555, GitHub mitcad/Mitcad#1587): the
// window manager may minimize a panel's window (with the main window, or on
// its own, as GNOME on XWayland did with the Browser) without the panel
// being hidden. Qt turns the panel's View › Panels entry off then, and the
// entry turned on again only shows a hidden panel, so the panel stayed away
// until a restart. The entry turned on now brings such a window back
// (showAgain), and a panel MitCad shows again (after the Start page, its
// design's tab, the active design's panels) is shown as a window on the
// screen, never minimized again: it has no minimize button and no task bar
// entry to bring it back.
//
// A panel the system minimizes right after MitCad shows it (mitcad#4889,
// GitHub mitcad/Mitcad#1668): GNOME on XWayland minimized the Browser 66 ms
// after a design was opened again from the Start page, with no input. Qt
// keeps the _NET_WM_STATE atoms it finds on an unmapped window when it maps
// it (it only adds its own), so a hidden state the window manager left on
// the window while it was shown and hidden again within milliseconds (the
// Start page left, then the design's panel layout restored) came back with
// the map, and a window mapped with _NET_WM_STATE_HIDDEN is minimized once
// placed. Before each show by MitCad that state is dropped from the window;
// a panel the system still minimizes shortly after such a show (while the
// main window is not minimized) is shown again, once per show. And a panel
// the system minimized on its own comes back when the main window is
// restored from minimized, as those minimized with it do.

#include <QElapsedTimer>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QString>
#include <Qt>
#include <QtGlobal>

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

  // Whether install() gave `dock` this behaviour.
  static bool installedOn(const QDockWidget* dock);

  // A floating `dock` of install()'s, hidden, made the system's window now,
  // at the place it has, so that its next show maps it once and as it
  // stays (mitcad#4334: a restored arrangement). Nothing for one that is
  // docked or shown (Show makes that one the system's window as before).
  static void prepare(QDockWidget* dock);

  // The actions whose window shortcuts work while `root` (a top-level
  // window) is active: those of its shown, enabled widgets, and those of
  // the menus whose own action is among them (a menu bar's menus and their
  // submenus). Not those of the windows of their own inside it (a floating
  // dock, a context menu).
  static QList<QAction*> windowShortcuts(const QWidget* root);

  // Whether `dock`'s window is owned by its main window's top-level window
  // (that window's native window is its transient parent).
  static bool isOwnedByMainWindow(const QDockWidget* dock);

  // Whether the system hid `dock`'s floating window (minimized it) while
  // the panel is not hidden: Qt's View › Panels entry is off, the panel is
  // not on the screen, and Qt's entry turned on would not show it.
  static bool hiddenBySystem(const QDockWidget* dock);

  // Brings back `dock`'s window the system hid (hiddenBySystem): no longer
  // minimized, shown, raised and active; its entry is on again. Returns
  // whether there was such a window; nothing for any other dock.
  static bool showAgain(QDockWidget* dock);

  // How long after MitCad shows a floating panel a minimizing of its window
  // by the system (the main window not minimized) is taken as the window
  // manager's own and undone (mitcad#4889): 1000 ms. Returns the previous
  // value; tests that minimize a panel as the system would later set 0.
  static int setMinimizedAfterShowWindow(int milliseconds);

  // What the window system holds of a floated panel's native window
  // (mitcad#4368), read back from it: on X11 its WM_TRANSIENT_FOR,
  // _NET_WM_STATE and _NET_WM_WINDOW_TYPE, on Windows its owner
  // (GetWindow GW_OWNER) and its styles. For the UI tests, which check what
  // the task bar is given; the offscreen and other platforms read nothing.
  struct SystemOwnership {
    // Read: X11 or Windows, both windows created.
    bool readable = false;
    // The owner the system holds is the main window's top-level window.
    bool owned = false;
    // No task bar entry of its own asked for: X11
    // _NET_WM_STATE_SKIP_TASKBAR, Windows no WS_EX_APPWINDOW.
    bool outOfTaskBar = false;
    // Still a normal window the system tiles, maximizes and resizes: X11
    // _NET_WM_WINDOW_TYPE_NORMAL first, Windows a title bar, sizing
    // borders, a maximize box and no WS_EX_TOOLWINDOW (mitcad#3259).
    bool normalWindow = false;
    // The native windows: the panel's and the main window's.
    quintptr window = 0;
    quintptr mainWindow = 0;
    // What was read, for the log.
    QString detail;
  };
  static SystemOwnership systemOwnership(const QDockWidget* dock);

  // Whether systemOwnership can read anything on this platform (X11 or
  // Windows).
  static bool systemOwnershipReadable();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  explicit FloatingPanelWindow(QDockWidget* dock);
  void schedule();
  void apply();
  void own(bool beforeShow);
  void waitForOwner(QWidget* owner);
  void watchOwnerState(QWidget* owner);
  void bringBack(const QString& why);
  void lendShortcuts();
  void returnShortcuts();

  QDockWidget* m_dock;
  bool m_pending = false;
  QList<QPointer<QAction>> m_lent;
  // The main window's top-level window, watched until it has a native
  // window of its own.
  QPointer<QWidget> m_waitedOwner;
  // The main window's top-level window that owns the panel's, watched for
  // its restore from minimized (mitcad#4889).
  QPointer<QWidget> m_stateOwner;
  // Since MitCad last showed the panel's window (a Show not sent by the
  // system); invalid once a minimize by the system after it was undone.
  QElapsedTimer m_shownByMitCad;
  bool m_bringingBack = false;
};

} // namespace mitcad
