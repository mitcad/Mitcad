// SPDX-License-Identifier: MIT
#include "framework/FloatingPanelWindow.hpp"

#include <QAction>
#include <QDockWidget>
#include <QEvent>
#include <QMenu>
#include <QMenuBar>
#include <QRect>
#include <QSet>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include <utility>

namespace mitcad {
namespace {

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

bool FloatingPanelWindow::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_dock) {
    switch (event->type()) {
    case QEvent::Show:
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
  if (dock->isActiveWindow()) {
    lendShortcuts();
  }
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
