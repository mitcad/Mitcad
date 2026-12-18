// SPDX-License-Identifier: MIT
#include "framework/FloatingPanelWindow.hpp"

#include <QAction>
#include <QDockWidget>
#include <QEvent>
#include <QGuiApplication>
#include <QMenu>
#include <QMenuBar>
#include <QRect>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QWidget>
#include <QWindow>
#include <QWindowStateChangeEvent>
#include <QtLogging>

#include <algorithm>
#include <utility>

#ifdef Q_OS_LINUX
#include <xcb/xcb.h>

#include <cstdint>
#include <cstdlib>
#include <cstring>
#endif

#ifdef Q_OS_WIN
// The panel's owner and styles as Windows holds them (systemOwnership,
// mitcad#4368). After every other header, so that none of them meets
// windows.h's macros.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace mitcad {
namespace {

// FloatingPanelWindow::setMinimizedAfterShowWindow (mitcad#4889).
int minimizedAfterShowMs = 1000;

// The main window's top-level window (a document frame or the main window
// itself), which owns the floating panel's window.
QWidget* ownerOf(const QDockWidget* dock) {
  QWidget* parent = dock->parentWidget();
  QWidget* owner = parent != nullptr ? parent->window() : nullptr;
  return owner != dock ? owner : nullptr;
}

#ifdef Q_OS_LINUX
// X11 (mitcad#4326): Qt writes WM_TRANSIENT_FOR only for dialogs, tool
// windows and the like, and deletes it when it maps any other window, so a
// normal window owned by the main window is listed in the task bar as a
// window of its own. The panel's window says itself that it belongs to the
// main window and is left out of the task bar.
xcb_connection_t* x11Connection() {
  auto* x11 = qGuiApp != nullptr ? qGuiApp->nativeInterface<QNativeInterface::QX11Application>() : nullptr;
  return x11 != nullptr ? x11->connection() : nullptr;
}

xcb_atom_t x11Atom(xcb_connection_t* connection, const char* name) {
  xcb_intern_atom_reply_t* reply = xcb_intern_atom_reply(
      connection, xcb_intern_atom(connection, 0, static_cast<std::uint16_t>(std::strlen(name)), name), nullptr);
  if (reply == nullptr) {
    return XCB_ATOM_NONE;
  }
  const xcb_atom_t atom = reply->atom;
  std::free(reply);
  return atom;
}

// The atoms of a window's atom list `state` (its _NET_WM_STATE, or its
// _NET_WM_WINDOW_TYPE).
QList<xcb_atom_t> x11NetWmState(xcb_connection_t* connection, xcb_window_t window, xcb_atom_t state) {
  QList<xcb_atom_t> atoms;
  xcb_get_property_reply_t* reply = xcb_get_property_reply(
      connection, xcb_get_property(connection, 0, window, state, XCB_ATOM_ATOM, 0, 1024), nullptr);
  if (reply != nullptr) {
    if (reply->format == 32 && reply->type == XCB_ATOM_ATOM) {
      const auto* values = static_cast<const xcb_atom_t*>(xcb_get_property_value(reply));
      const int count = xcb_get_property_value_length(reply) / static_cast<int>(sizeof(xcb_atom_t));
      for (int i = 0; i < count; ++i) {
        atoms.append(values[i]);
      }
    }
    std::free(reply);
  }
  return atoms;
}

// Before the window is mapped (EWMH: the client sets _NET_WM_STATE itself
// then): Qt adds its own states to those it finds when it maps the window,
// and removes none. A _NET_WM_STATE_HIDDEN found there was left by the
// window manager while the window was last shown (a show and a hide within
// milliseconds, mitcad#4889): mapped with it, the window is minimized once
// placed. Dropped; returns whether it was there.
bool skipTaskbarBeforeMap(xcb_connection_t* connection, xcb_window_t window) {
  const xcb_atom_t state = x11Atom(connection, "_NET_WM_STATE");
  const xcb_atom_t skip = x11Atom(connection, "_NET_WM_STATE_SKIP_TASKBAR");
  const xcb_atom_t hidden = x11Atom(connection, "_NET_WM_STATE_HIDDEN");
  if (state == XCB_ATOM_NONE || skip == XCB_ATOM_NONE) {
    return false;
  }
  QList<xcb_atom_t> atoms = x11NetWmState(connection, window, state);
  const bool wasHidden = hidden != XCB_ATOM_NONE && atoms.removeAll(hidden) > 0;
  if (atoms.contains(skip) && !wasHidden) {
    return false;
  }
  if (!atoms.contains(skip)) {
    atoms.append(skip);
  }
  xcb_change_property(connection, XCB_PROP_MODE_REPLACE, window, state, XCB_ATOM_ATOM, 32,
                      static_cast<std::uint32_t>(atoms.size()), atoms.constData());
  xcb_flush(connection);
  return wasHidden;
}

// The names of the atoms in `window`'s atom list `property`, joined with
// ", "; "none" for none.
QString x11AtomNames(xcb_connection_t* connection, xcb_window_t window, xcb_atom_t property) {
  QStringList names;
  if (property != XCB_ATOM_NONE) {
    for (const xcb_atom_t atom : x11NetWmState(connection, window, property)) {
      xcb_get_atom_name_reply_t* name =
          xcb_get_atom_name_reply(connection, xcb_get_atom_name(connection, atom), nullptr);
      if (name != nullptr) {
        names << QString::fromLatin1(xcb_get_atom_name_name(name), xcb_get_atom_name_name_length(name));
        std::free(name);
      }
    }
  }
  return names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
}

// "WM_STATE iconic; _NET_WM_STATE: _NET_WM_STATE_HIDDEN, …" for the log
// (mitcad#4889): what the window manager says of the panel's window.
QString x11StateText(xcb_connection_t* connection, xcb_window_t window) {
  QString wmState = QStringLiteral("none");
  const xcb_atom_t wmStateAtom = x11Atom(connection, "WM_STATE");
  if (wmStateAtom != XCB_ATOM_NONE) {
    xcb_get_property_reply_t* reply = xcb_get_property_reply(
        connection, xcb_get_property(connection, 0, window, wmStateAtom, wmStateAtom, 0, 2), nullptr);
    if (reply != nullptr) {
      if (reply->format == 32 && xcb_get_property_value_length(reply) >= static_cast<int>(sizeof(std::uint32_t))) {
        const auto* values = static_cast<const std::uint32_t*>(xcb_get_property_value(reply));
        switch (values[0]) {
        case 0:
          wmState = QStringLiteral("withdrawn");
          break;
        case 1:
          wmState = QStringLiteral("normal");
          break;
        case 3:
          wmState = QStringLiteral("iconic");
          break;
        default:
          wmState = QString::number(values[0]);
          break;
        }
      }
      std::free(reply);
    }
  }
  const xcb_atom_t state = x11Atom(connection, "_NET_WM_STATE");
  return QStringLiteral("WM_STATE %1; _NET_WM_STATE: %2")
      .arg(wmState, x11AtomNames(connection, window, state));
}

// The window that `window`'s WM_TRANSIENT_FOR names; 0 for none
// (systemOwnership, mitcad#4368).
xcb_window_t x11TransientFor(xcb_connection_t* connection, xcb_window_t window) {
  xcb_window_t owner = 0;
  xcb_get_property_reply_t* reply = xcb_get_property_reply(
      connection, xcb_get_property(connection, 0, window, XCB_ATOM_WM_TRANSIENT_FOR, XCB_ATOM_WINDOW, 0, 1), nullptr);
  if (reply != nullptr) {
    if (reply->format == 32 && reply->type == XCB_ATOM_WINDOW &&
        xcb_get_property_value_length(reply) >= static_cast<int>(sizeof(xcb_window_t))) {
      owner = *static_cast<const xcb_window_t*>(xcb_get_property_value(reply));
    }
    std::free(reply);
  }
  return owner;
}

// After the window is mapped (Qt has deleted WM_TRANSIENT_FOR when it
// mapped it): the owner, and the task bar's state asked of the window
// manager once more, in case it dropped it.
void ownAfterMap(xcb_connection_t* connection, xcb_window_t window, xcb_window_t owner) {
  xcb_change_property(connection, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_TRANSIENT_FOR, XCB_ATOM_WINDOW, 32, 1,
                      &owner);
  const xcb_atom_t state = x11Atom(connection, "_NET_WM_STATE");
  const xcb_atom_t skip = x11Atom(connection, "_NET_WM_STATE_SKIP_TASKBAR");
  xcb_query_tree_reply_t* tree = xcb_query_tree_reply(connection, xcb_query_tree(connection, window), nullptr);
  if (tree != nullptr && state != XCB_ATOM_NONE && skip != XCB_ATOM_NONE) {
    xcb_client_message_event_t message;
    std::memset(&message, 0, sizeof(message));
    message.response_type = XCB_CLIENT_MESSAGE;
    message.format = 32;
    message.window = window;
    message.type = state;
    message.data.data32[0] = 1; // _NET_WM_STATE_ADD
    message.data.data32[1] = skip;
    message.data.data32[2] = 0;
    message.data.data32[3] = 1; // from an application
    xcb_send_event(connection, 0, tree->root,
                   XCB_EVENT_MASK_SUBSTRUCTURE_REDIRECT | XCB_EVENT_MASK_SUBSTRUCTURE_NOTIFY,
                   reinterpret_cast<const char*>(&message));
  }
  std::free(tree);
  xcb_flush(connection);
}
#endif

// A widget's actions with window shortcuts, and those of the menus they
// open (a menu bar's menus, their submenus), each once.
void collectShortcuts(const QList<QAction*>& actions, QList<QAction*>& found, QSet<const QAction*>& seen) {
  for (QAction* action : actions) {
    if (action == nullptr || seen.contains(action)) {
      continue;
    }
    seen.insert(action);
    if (action->shortcutContext() == Qt::WindowShortcut && !action->shortcuts().isEmpty()) {
      found.append(action);
    }
    if (const QMenu* menu = action->menu()) {
      collectShortcuts(menu->actions(), found, seen);
    }
  }
}

// Shown as Qt's shortcuts count it: a menu bar the system shows (macOS)
// counts as shown while it belongs to a window.
bool shownForShortcuts(const QWidget* widget) {
  if (widget->isVisible()) {
    return true;
  }
  const auto* bar = qobject_cast<const QMenuBar*>(widget);
  return bar != nullptr && bar->isNativeMenuBar() && bar->parentWidget() != nullptr;
}

} // namespace

void FloatingPanelWindow::install(QDockWidget* dock) {
  if (dock != nullptr &&
      dock->findChild<QObject*>(QStringLiteral("floatingPanelWindow"), Qt::FindDirectChildrenOnly) == nullptr) {
    new FloatingPanelWindow(dock);
  }
}

FloatingPanelWindow::FloatingPanelWindow(QDockWidget* dock) : QObject(dock), m_dock(dock) {
  setObjectName(QStringLiteral("floatingPanelWindow"));
  dock->installEventFilter(this);
  connect(dock, &QDockWidget::topLevelChanged, this, [this] { schedule(); });
  connect(dock, &QDockWidget::featuresChanged, this, [this] { schedule(); });
  // View › Panels and the window's menu of its panels (the dock's own
  // action): Qt shows a hidden dock when its entry is turned on, not one
  // whose window the system minimized, though Qt turned the entry off for
  // that one too (mitcad#4555). Run after Qt's own handler.
  connect(dock->toggleViewAction(), &QAction::triggered, this, [this](bool on) {
    if (on) {
      showAgain(m_dock);
    }
  });
  if (dock->isFloating()) {
    schedule();
  }
}

Qt::WindowFlags FloatingPanelWindow::windowFlags(bool closable) {
  // The full screen button is macOS's (Qt ignores it elsewhere), where the
  // system's tiling is offered from the window's green button.
  Qt::WindowFlags flags = Qt::Window | Qt::CustomizeWindowHint | Qt::WindowTitleHint | Qt::WindowSystemMenuHint |
                          Qt::WindowMaximizeButtonHint | Qt::WindowFullscreenButtonHint;
  if (closable) {
    flags |= Qt::WindowCloseButtonHint;
  }
  return flags;
}

bool FloatingPanelWindow::isSystemWindow(const QDockWidget* dock) {
  return dock != nullptr && dock->isWindow() && dock->windowType() == Qt::Window &&
         !dock->windowFlags().testFlag(Qt::FramelessWindowHint);
}

bool FloatingPanelWindow::installedOn(const QDockWidget* dock) {
  return dock != nullptr &&
         dock->findChild<QObject*>(QStringLiteral("floatingPanelWindow"), Qt::FindDirectChildrenOnly) != nullptr;
}

void FloatingPanelWindow::prepare(QDockWidget* dock) {
  if (!installedOn(dock) || !dock->isFloating() || !dock->isHidden()) {
    return;
  }
  const Qt::WindowFlags wanted = windowFlags(dock->features().testFlag(QDockWidget::DockWidgetClosable));
  if (dock->windowFlags() == wanted) {
    return;
  }
  // The main window without a native window yet (a start): Qt's tool window
  // until it has one to own the panel's (apply, mitcad#4326).
  const QWidget* owner = ownerOf(dock);
  if (owner != nullptr && owner->windowHandle() == nullptr) {
    return;
  }
  // Hidden: setWindowFlags shows nothing; the place stays.
  const QRect geometry = dock->geometry();
  dock->setWindowFlags(wanted);
  dock->setGeometry(geometry);
  qInfo().noquote() << QStringLiteral("Floating panel %1: a window of the system's own").arg(dock->objectName());
}

QList<QAction*> FloatingPanelWindow::windowShortcuts(const QWidget* root) {
  QList<QAction*> found;
  if (root == nullptr) {
    return found;
  }
  QSet<const QAction*> seen;
  QList<const QWidget*> widgets{root};
  for (const QWidget* child : root->findChildren<QWidget*>()) {
    widgets.append(child);
  }
  for (const QWidget* widget : std::as_const(widgets)) {
    // Inside the window itself: a floating dock, a menu or a popup is a
    // window of its own, whose shortcuts Qt does not take for this one.
    if (widget->window() != root || !widget->isEnabled() || !shownForShortcuts(widget)) {
      continue;
    }
    collectShortcuts(widget->actions(), found, seen);
  }
  return found;
}

bool FloatingPanelWindow::isOwnedByMainWindow(const QDockWidget* dock) {
  if (dock == nullptr || dock->windowHandle() == nullptr) {
    return false;
  }
  const QWidget* owner = ownerOf(dock);
  return owner != nullptr && owner->windowHandle() != nullptr &&
         dock->windowHandle()->transientParent() == owner->windowHandle();
}

bool FloatingPanelWindow::hiddenBySystem(const QDockWidget* dock) {
  return dock != nullptr && dock->isFloating() && !dock->isHidden() && dock->isMinimized();
}

bool FloatingPanelWindow::showAgain(QDockWidget* dock) {
  if (!hiddenBySystem(dock)) {
    return false;
  }
  // No longer minimized: on X11 a map request, which the window manager
  // takes as the window wanted on the screen again. Qt then sends the
  // dock's Show, which turns its entry on.
  dock->setWindowState(dock->windowState() & ~Qt::WindowMinimized);
  if (!dock->isVisible()) {
    dock->show();
  }
  dock->raise();
  dock->activateWindow();
  qInfo().noquote() << QStringLiteral("Floating panel %1: shown again after the system hid its window")
                           .arg(dock->objectName());
  return true;
}

int FloatingPanelWindow::setMinimizedAfterShowWindow(int milliseconds) {
  return std::exchange(minimizedAfterShowMs, std::max(0, milliseconds));
}

bool FloatingPanelWindow::systemOwnershipReadable() {
#if defined(Q_OS_WIN)
  return QGuiApplication::platformName() == QStringLiteral("windows");
#elif defined(Q_OS_LINUX)
  return x11Connection() != nullptr;
#else
  return false;
#endif
}

FloatingPanelWindow::SystemOwnership FloatingPanelWindow::systemOwnership(const QDockWidget* dock) {
  SystemOwnership result;
  const QWidget* owner = dock != nullptr ? ownerOf(dock) : nullptr;
  if (owner == nullptr || !systemOwnershipReadable()) {
    result.detail = QStringLiteral("nothing read on this platform");
    return result;
  }
  result.window = static_cast<quintptr>(dock->internalWinId());
  result.mainWindow = static_cast<quintptr>(owner->internalWinId());
  if (result.window == 0 || result.mainWindow == 0) {
    result.detail = QStringLiteral("no native window yet");
    return result;
  }
  result.readable = true;
#if defined(Q_OS_WIN)
  // An owned window without WS_EX_APPWINDOW has no task bar button of its
  // own; a tool window (WS_EX_TOOLWINDOW) would have none either, but the
  // system snaps and maximizes it as it does no normal window.
  const auto panel = reinterpret_cast<HWND>(result.window);
  const auto mainWindow = reinterpret_cast<HWND>(result.mainWindow);
  const HWND systemOwner = GetWindow(panel, GW_OWNER);
  const auto style = static_cast<ULONG_PTR>(GetWindowLongPtrW(panel, GWL_STYLE));
  const auto exStyle = static_cast<ULONG_PTR>(GetWindowLongPtrW(panel, GWL_EXSTYLE));
  const auto has = [](ULONG_PTR bits, ULONG_PTR flag) { return (bits & flag) == flag; };
  const bool appWindow = has(exStyle, static_cast<ULONG_PTR>(WS_EX_APPWINDOW));
  const bool toolWindow = has(exStyle, static_cast<ULONG_PTR>(WS_EX_TOOLWINDOW));
  const bool caption = has(style, static_cast<ULONG_PTR>(WS_CAPTION));
  const bool sizing = has(style, static_cast<ULONG_PTR>(WS_THICKFRAME));
  const bool maximize = has(style, static_cast<ULONG_PTR>(WS_MAXIMIZEBOX));
  result.owned = systemOwner == mainWindow;
  result.outOfTaskBar = !appWindow;
  result.normalWindow = caption && sizing && maximize && !toolWindow;
  const auto yesNo = [](bool on) { return on ? QStringLiteral("yes") : QStringLiteral("no"); };
  result.detail = QStringLiteral("GW_OWNER 0x%1, WS_EX_APPWINDOW %2, WS_EX_TOOLWINDOW %3, caption %4, "
                                 "sizing border %5, maximize box %6")
                      .arg(QString::number(reinterpret_cast<quintptr>(systemOwner), 16), yesNo(appWindow),
                           yesNo(toolWindow), yesNo(caption), yesNo(sizing), yesNo(maximize));
#elif defined(Q_OS_LINUX)
  xcb_connection_t* connection = x11Connection();
  const auto panel = static_cast<xcb_window_t>(result.window);
  const xcb_window_t transientFor = x11TransientFor(connection, panel);
  const xcb_atom_t state = x11Atom(connection, "_NET_WM_STATE");
  const xcb_atom_t skip = x11Atom(connection, "_NET_WM_STATE_SKIP_TASKBAR");
  const xcb_atom_t type = x11Atom(connection, "_NET_WM_WINDOW_TYPE");
  const xcb_atom_t normal = x11Atom(connection, "_NET_WM_WINDOW_TYPE_NORMAL");
  const QList<xcb_atom_t> states =
      state != XCB_ATOM_NONE ? x11NetWmState(connection, panel, state) : QList<xcb_atom_t>();
  const QList<xcb_atom_t> types = type != XCB_ATOM_NONE ? x11NetWmState(connection, panel, type) : QList<xcb_atom_t>();
  result.owned = transientFor != 0 && transientFor == static_cast<xcb_window_t>(result.mainWindow);
  result.outOfTaskBar = skip != XCB_ATOM_NONE && states.contains(skip);
  result.normalWindow = normal != XCB_ATOM_NONE && !types.isEmpty() && types.first() == normal;
  result.detail = QStringLiteral("WM_TRANSIENT_FOR %1; _NET_WM_STATE: %2; _NET_WM_WINDOW_TYPE: %3")
                      .arg(transientFor != 0 ? QStringLiteral("0x%1").arg(transientFor, 0, 16) : QStringLiteral("none"),
                           x11AtomNames(connection, panel, state), x11AtomNames(connection, panel, type));
#endif
  return result;
}

bool FloatingPanelWindow::eventFilter(QObject* watched, QEvent* event) {
  if (watched != m_dock) {
    if (m_waitedOwner != nullptr && watched == m_waitedOwner.data() &&
        (event->type() == QEvent::Show || event->type() == QEvent::WinIdChange)) {
      // The main window has its native window now: the panel can be owned.
      if (watched != m_stateOwner.data()) {
        watched->removeEventFilter(this);
      }
      m_waitedOwner = nullptr;
      schedule();
    }
    if (m_stateOwner != nullptr && watched == m_stateOwner.data() && event->type() == QEvent::WindowStateChange) {
      // The main window restored from minimized (mitcad#4889): a panel the
      // system minimized on its own comes back with it, as those it
      // minimized with the main window do. After the system's own restore
      // of those: only one still minimized then.
      const bool was = static_cast<const QWindowStateChangeEvent*>(event)->oldState().testFlag(Qt::WindowMinimized);
      if (was && !m_stateOwner->isMinimized()) {
        QTimer::singleShot(0, this, [this] {
          if (hiddenBySystem(m_dock) && m_stateOwner != nullptr && !m_stateOwner->isMinimized()) {
            bringBack(QStringLiteral("with the main window"));
          }
        });
      }
    }
    return QObject::eventFilter(watched, event);
  }
  if (watched == m_dock) {
    switch (event->type()) {
    case QEvent::Show:
      // Sent before the window is shown on the screen: owned before the
      // system sees it (Windows takes the owner, Wayland the parent and X11
      // the task bar's state when the window is shown). A spontaneous Show
      // is the system's showing a window it had minimized: mapped already.
      if (isSystemWindow(m_dock)) {
        own(!event->spontaneous());
      }
      // Shown by MitCad (the Start page left, its design's tab chosen, View
      // › Panels) after the system had minimized its window: on the screen,
      // not mapped minimized again, which only its entry turned off told
      // (mitcad#4555). After own: the task bar's state is the window's
      // before the system sees it again.
      if (!event->spontaneous() && m_dock->isWindow() && m_dock->isMinimized()) {
        m_dock->setWindowState(m_dock->windowState() & ~Qt::WindowMinimized);
        qInfo().noquote() << QStringLiteral("Floating panel %1: shown again, no longer minimized")
                                 .arg(m_dock->objectName());
      }
      // A minimize by the system shortly after this show is undone
      // (mitcad#4889); not after a show of bringBack's own.
      if (!event->spontaneous() && m_dock->isWindow() && !m_bringingBack) {
        m_shownByMitCad.start();
      }
      // Floated with its Float button, by the window's menu or a restored
      // arrangement, or dropped after a drag out of its dock (Qt shows it
      // again without the drag's window flags).
      schedule();
      break;
    case QEvent::WindowActivate:
      if (isSystemWindow(m_dock)) {
        lendShortcuts();
      }
      break;
    case QEvent::WindowStateChange: {
      // The system's minimizing and restoring of the panel's window
      // (mitcad#4555): its View › Panels entry goes off and on with it.
      const bool was = static_cast<const QWindowStateChangeEvent*>(event)->oldState().testFlag(Qt::WindowMinimized);
      if (m_dock->isWindow() && was != m_dock->isMinimized()) {
        qInfo().noquote() << QStringLiteral("Floating panel %1: %2")
                                 .arg(m_dock->objectName(), m_dock->isMinimized() ? QStringLiteral("minimized")
                                                                                  : QStringLiteral("no longer minimized"));
#ifdef Q_OS_LINUX
        // What the window manager says of the window (mitcad#4889).
        if (xcb_connection_t* connection = x11Connection(); connection != nullptr && m_dock->internalWinId() != 0) {
          qInfo().noquote() << QStringLiteral("Floating panel %1: %2")
                                   .arg(m_dock->objectName(),
                                        x11StateText(connection, static_cast<xcb_window_t>(m_dock->internalWinId())));
        }
#endif
      }
      // Minimized by the system right after MitCad showed it, the main
      // window not minimized (mitcad#4889: GNOME on XWayland minimized the
      // Browser 66 ms after the design was opened again, with no input):
      // shown again, once per show. Weighed after the event, when the main
      // window's own minimizing (which takes its panels with it) has come.
      if (!was && m_dock->isWindow() && m_dock->isMinimized() && m_shownByMitCad.isValid() &&
          m_shownByMitCad.elapsed() < minimizedAfterShowMs) {
        m_shownByMitCad.invalidate();
        QTimer::singleShot(0, this, [this] {
          const QWidget* owner = ownerOf(m_dock);
          if (hiddenBySystem(m_dock) && (owner == nullptr || !owner->isMinimized())) {
            bringBack(QStringLiteral("right after it was shown"));
          }
        });
      }
      break;
    }
    default:
      break;
    }
  }
  return QObject::eventFilter(watched, event);
}

void FloatingPanelWindow::schedule() {
  if (m_pending) {
    return;
  }
  m_pending = true;
  // After Qt has made the dock's window what it is about to be: Qt sets the
  // flags of a floating dock itself, right before it shows it.
  QTimer::singleShot(0, this, [this] { apply(); });
}

void FloatingPanelWindow::apply() {
  m_pending = false;
  QDockWidget* dock = m_dock;
  if (!dock->isFloating()) {
    returnShortcuts();
    return;
  }
  const Qt::WindowFlags flags = dock->windowFlags();
  // Dragged out of its dock: Qt moves the window until the drop, then shows
  // it again without this flag (Show, scheduled again).
  if (flags.testFlag(Qt::X11BypassWindowManagerHint)) {
    return;
  }
  // A panel restored floating before the main window has a native window
  // (mitcad#4326): Qt's tool window, which has no task bar entry, until the
  // main window has one to own the panel's.
  QWidget* owner = ownerOf(dock);
  if (owner != nullptr && owner->windowHandle() == nullptr) {
    waitForOwner(owner);
    return;
  }
  const Qt::WindowFlags wanted = windowFlags(dock->features().testFlag(QDockWidget::DockWidgetClosable));
  if (flags != wanted) {
    // The panel's own area stays where it is; the system's title bar and
    // borders come around it. setWindowFlags hides the window.
    const QRect geometry = dock->geometry();
    const bool hidden = dock->isHidden();
    const bool active = dock->isActiveWindow();
    dock->setWindowFlags(wanted);
    dock->setGeometry(geometry);
    if (!hidden) {
      dock->show();
      if (active) {
        dock->activateWindow();
      }
    }
    qInfo().noquote() << QStringLiteral("Floating panel %1: a window of the system's own").arg(dock->objectName());
  }
  if (isSystemWindow(dock) && dock->isVisible()) {
    own(false);
  }
  if (dock->isActiveWindow()) {
    lendShortcuts();
  }
}

void FloatingPanelWindow::own(bool beforeShow) {
  QWidget* owner = ownerOf(m_dock);
  QWindow* window = m_dock->windowHandle();
  QWindow* ownerWindow = owner != nullptr ? owner->windowHandle() : nullptr;
  if (window == nullptr || ownerWindow == nullptr) {
    return;
  }
  watchOwnerState(owner);
  if (window->transientParent() != ownerWindow) {
    window->setTransientParent(ownerWindow);
    qInfo().noquote() << QStringLiteral("Floating panel %1: owned by the main window").arg(m_dock->objectName());
  }
#ifdef Q_OS_LINUX
  xcb_connection_t* connection = x11Connection();
  const auto panel = static_cast<xcb_window_t>(m_dock->internalWinId());
  const auto mainWindow = static_cast<xcb_window_t>(owner->internalWinId());
  if (connection == nullptr || panel == 0 || mainWindow == 0) {
    return;
  }
  if (beforeShow) {
    if (skipTaskbarBeforeMap(connection, panel)) {
      qInfo().noquote() << QStringLiteral("Floating panel %1: a hidden state the system left on its window dropped")
                               .arg(m_dock->objectName());
    }
  } else {
    ownAfterMap(connection, panel, mainWindow);
  }
#else
  Q_UNUSED(beforeShow);
#endif
}

void FloatingPanelWindow::waitForOwner(QWidget* owner) {
  if (m_waitedOwner == owner) {
    return;
  }
  if (m_waitedOwner != nullptr && m_waitedOwner != m_stateOwner) {
    m_waitedOwner->removeEventFilter(this);
  }
  m_waitedOwner = owner;
  owner->installEventFilter(this);
}

void FloatingPanelWindow::watchOwnerState(QWidget* owner) {
  if (m_stateOwner == owner) {
    return;
  }
  if (m_stateOwner != nullptr && m_stateOwner != m_waitedOwner) {
    m_stateOwner->removeEventFilter(this);
  }
  m_stateOwner = owner;
  if (owner != nullptr) {
    owner->installEventFilter(this);
  }
}

void FloatingPanelWindow::bringBack(const QString& why) {
  // As showAgain, without taking the keys from the main window: no longer
  // minimized (on X11 a map request the window manager takes as the window
  // wanted on the screen), shown, raised. Qt's Show turns its entry on.
  m_bringingBack = true;
  m_dock->setWindowState(m_dock->windowState() & ~Qt::WindowMinimized);
  if (!m_dock->isVisible()) {
    m_dock->show();
  }
  m_dock->raise();
  m_bringingBack = false;
  qInfo().noquote() << QStringLiteral("Floating panel %1: shown again after the system minimized it %2")
                           .arg(m_dock->objectName(), why);
}

void FloatingPanelWindow::lendShortcuts() {
  returnShortcuts();
  const QWidget* parent = m_dock->parentWidget();
  if (parent == nullptr) {
    return;
  }
  const QList<QAction*> own = m_dock->actions();
  for (QAction* action : windowShortcuts(parent->window())) {
    if (!own.contains(action)) {
      m_dock->addAction(action);
      m_lent.append(action);
    }
  }
}

void FloatingPanelWindow::returnShortcuts() {
  for (const QPointer<QAction>& action : std::as_const(m_lent)) {
    if (action != nullptr) {
      m_dock->removeAction(action);
    }
  }
  m_lent.clear();
}

} // namespace mitcad
