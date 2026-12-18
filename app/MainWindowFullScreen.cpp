// SPDX-License-Identifier: MIT
// View › Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937; app/COMMANDS.md,
// "Full Screen"): the design's window over the whole screen, without its
// frame and the desktop's bars, for more room on a small screen.
//   - The system's own full screen of the top-level window that shows the
//     design (a document frame's too): only its full-screen state is turned
//     on or off, so that a maximized window comes back maximized and a
//     normal one at its normal place and size (the system and Qt keep it).
//   - F11 on Windows and Linux. It gives way to a key the user bound
//     (CommandDef::defaultKeyYields): a command that has F11 as its own key
//     keeps it, Full Screen has no key meanwhile and nothing is disabled.
//     macOS has no default key: the system's own Control+Command+F and the
//     window's green button, which this entry follows as well.
//   - The check mark follows the window's state however it changed (the
//     system's keys or buttons, a restored window place), also after the
//     design moved to another window.
//   - macOS animates the system's full screen (about a second): Qt tells
//     the state asked for at once, the system's own only when the
//     animation has ended. The mark follows the system's state too when it
//     has arrived (mitcad#3150), logged for the UI tests to wait on.
//   - macOS: a normal window left full screen somewhere else than it was
//     (the system put it back at an older frame) is moved back to the
//     place and size it had when it was last normal outside full screen,
//     and a window that was zoomed is zoomed again when it is not
//     (mitcad#3150). Elsewhere the platform's own restore is kept.
//   - Windows: the window has a one-pixel border in full screen (Qt's
//     border in full screen, set for every window at the start,
//     platform/WindowsFullScreen.hpp), without which the drop-down menus,
//     Command Search and the other pop-ups stayed unseen under the
//     full-screen OpenGL window (mitcad#4097). Logged with the check mark.
// Logged:
//   Full screen entered (F11)       the command, with its key ("no key")
//   Full screen left (F11)
//   Full screen check mark on       the window's state changed
//   Full screen check mark off
//   Full screen system on           macOS: the system's full screen has
//   Full screen system off          ended its animation in or out
//   Full screen place restored: x,y wxh  macOS: put back where it was
//   Full screen zoom restored       macOS: zoomed again
//   Full screen pop-ups: shown over it (the window has a border)
//                                   Windows, after "check mark on" (or "may
//                                   stay unseen (the window has no border)")
#include "MainWindow.hpp"

#include <QAction>
#include <QEvent>
#include <QKeySequence>
#include <QObject>
#include <QPointer>
#include <QRect>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include "framework/CommandRegistry.hpp"
#include "platform/MacChrome.hpp"
#include "platform/WindowsFullScreen.hpp"

namespace mitcad {
namespace {

const QString kCommandId = QStringLiteral("view.full_screen");

// Keeps the entry's check mark with the full-screen state of the top-level
// window that shows the design, and follows the design to another one (a
// document frame's page moved).
class FullScreenMark final : public QObject {
public:
  FullScreenMark(QWidget* page, QAction* action) : QObject(page), m_page(page), m_action(action) {
    page->installEventFilter(this);
    // macOS: the end of the system's animation, also when the system's
    // keys or the green button started it (no-op elsewhere).
    mac::followSystemFullScreen(page, this, [this](bool on, bool ended) { systemChanged(on, ended); });
    follow();
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::ParentChange:
    case QEvent::Show:
      if (watched == m_page) follow();
      break;
    case QEvent::WindowStateChange:
      if (watched == m_top) {
        update();
        keepNormalPlace();
      }
      break;
    case QEvent::Move:
    case QEvent::Resize:
      if (watched == m_top) keepNormalPlace();
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void follow() {
    QWidget* top = m_page->window();
    if (top != m_top) {
      if (m_top != nullptr && m_top != m_page) m_top->removeEventFilter(this);
      m_top = top;
      m_normalKept = false;
      if (top != m_page) top->installEventFilter(this);
    }
    keepNormalPlace();
    update();
  }

  void update() {
    if (m_top != nullptr) mark(m_top->isFullScreen());
  }

  // macOS: the system's animated full screen of the window started (ended
  // false) or ended its way in or out (mitcad#3150).
  void systemChanged(bool on, bool ended) {
    // On the way out, the place is not kept until the restore below has
    // run: Qt may tell the window normal at its older frame first.
    m_systemMoving = !ended || !on;
    if (!ended) return;
    m_systemOn = on;
    qInfo().noquote() << (on ? QStringLiteral("Full screen system on") : QStringLiteral("Full screen system off"));
    mark(on);
    if (on) return;
    // After Qt's own handling of the end (its window state, a zoom asked
    // for meanwhile): a normal window back at the place it had, a zoomed
    // one zoomed again.
    QTimer::singleShot(0, this, [this] {
      m_systemMoving = false;
      restoreNormalPlace();
      keepNormalPlace();
    });
  }

  // The top-level window's place and size while it is normal, outside the
  // system's full screen and its animation: where leaving full screen
  // brings it back.
  void keepNormalPlace() {
    if (m_top == nullptr || !m_top->isVisible() || m_systemOn || m_systemMoving) return;
    if (m_top->windowState() & (Qt::WindowFullScreen | Qt::WindowMinimized)) return;
    m_zoomed = m_top->isMaximized();
    if (m_zoomed) return;
    m_normal = m_top->geometry();
    m_normalKept = true;
  }

  void restoreNormalPlace() {
    if (m_top == nullptr || m_systemOn || m_systemMoving) return;
    if (m_top->windowState() & (Qt::WindowFullScreen | Qt::WindowMinimized)) return;
    if (m_zoomed) {
      // A zoomed window comes back zoomed: Qt's own zoom after the exit
      // does not always arrive (the View menu's way out reported it
      // normal).
      if (m_top->isMaximized()) return;
      m_top->setWindowState((m_top->windowState() & ~Qt::WindowFullScreen) | Qt::WindowMaximized);
      qInfo().noquote() << QStringLiteral("Full screen zoom restored");
      return;
    }
    if (!m_normalKept || m_top->isMaximized()) return;
    if (m_top->geometry() == m_normal) return;
    m_top->setGeometry(m_normal);
    qInfo().noquote() << QStringLiteral("Full screen place restored: %1,%2 %3x%4")
                             .arg(m_normal.x()).arg(m_normal.y()).arg(m_normal.width()).arg(m_normal.height());
  }

  void mark(bool on) {
    if (m_action == nullptr) return;
    // A triggered checkable action has turned its own mark already (the
    // command by its key or the menu): the mark is set from the window,
    // and logged when the window's state differs from the one last told.
    if (m_action->isChecked() != on) m_action->setChecked(on);
    if (on == m_on) return;
    m_on = on;
    qInfo().noquote() << (on ? QStringLiteral("Full screen check mark on") : QStringLiteral("Full screen check mark off"));
    // Windows (mitcad#4097): whether the system has the window with the
    // border that keeps the pop-ups visible over it; nothing elsewhere.
    if (const QString popups = on ? win::fullScreenPopupState(m_top) : QString(); !popups.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Full screen pop-ups: %1").arg(popups);
    }
  }

  QWidget* m_page;
  QPointer<QWidget> m_top;
  QPointer<QAction> m_action;
  bool m_on = false; // the state last logged
  // macOS (mitcad#3150): the system's full screen as it last told it, and
  // whether it is on its way in or out.
  bool m_systemOn = false;
  bool m_systemMoving = false;
  // The window's place while last normal outside full screen, and whether
  // it was zoomed (maximized) instead.
  QRect m_normal;
  bool m_normalKept = false;
  bool m_zoomed = false;
};

} // namespace

void MainWindow::registerFullScreenCommand() {
  CommandDef full;
  full.id = kCommandId;
  full.name = tr("Full Screen");
  full.icon = QStringLiteral("full-screen");
  full.tooltip = tr("Shows the window over the whole screen without its frame, or back as it was");
  full.kind = CommandDef::Kind::Action;
  full.mode = CommandDef::Mode::Any;
  full.duringCommands = true;
#ifndef Q_OS_MACOS
  // macOS keeps the system's own keys (fixedShortcutBindings'
  // window.full_screen) and the window's green button.
  full.shortcut = QKeySequence(Qt::Key_F11);
  full.defaultKeyYields = true;
#endif
  full.keywords = {QStringLiteral("full screen"), QStringLiteral("fullscreen"), QStringLiteral("F11"),
                   QStringLiteral("taskbar"),     QStringLiteral("frame"),      QStringLiteral("decorations"),
                   QStringLiteral("room"),        QStringLiteral("space"),      QStringLiteral("maximize")};
  // The AppKit frontend's window has its own.
  full.enabled = [this] { return !m_nativeUi; };
  full.run = [this] { toggleFullScreen(); };
  m_registry->add(full);
}

void MainWindow::setUpFullScreenCommand() {
  QAction* action = m_registry->action(kCommandId);
  if (action == nullptr) return;
  action->setCheckable(true);
  new FullScreenMark(this, action);
}

void MainWindow::toggleFullScreen() {
  QWidget* top = window();
  const bool enter = !top->isFullScreen();
  const QAction* action = m_registry->action(kCommandId);
  const QKeySequence key = action != nullptr ? action->shortcut() : QKeySequence();
  const QString keyText = key.isEmpty() ? QStringLiteral("no key") : key.toString(QKeySequence::PortableText);
  qInfo().noquote() << (enter ? QStringLiteral("Full screen entered (%1)") : QStringLiteral("Full screen left (%1)"))
                           .arg(keyText);
  // Only the full-screen state: a maximized window keeps its maximized
  // state under it and comes back maximized; a normal one comes back at
  // the place and size it had.
  top->setWindowState(top->windowState() ^ Qt::WindowFullScreen);
  if (enter) top->activateWindow();
}

} // namespace mitcad
