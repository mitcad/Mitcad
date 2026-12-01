// SPDX-License-Identifier: MIT
// The Docked layout's Command dock shown for a command's panel (mitcad#2857,
// GitHub mitcad/Mitcad#918; app/COMMANDS.md "The Command dock shown for a
// command's panel"). A command that opens its panel while the Command dock
// is closed (its title row's ×, Command unticked in the window's menu of its
// panels or in View › Panels) shows the dock again where it was, at its
// size, so that the inputs and OK and Cancel are in sight; OK or Cancel
// closes it again. A dock already shown stays shown; a dock the user shows
// or hides while the command is open stays as the user left it.
#include "MainWindow.hpp"

#include <functional>
#include <utility>

#include <QAction>
#include <QDockWidget>
#include <QEvent>
#include <QtLogging>

namespace mitcad {

namespace {

// The Command dock's close button (and a floated dock's own window close):
// the user's choice, as the dock's toggle in a menu is.
class CommandDockCloseWatch final : public QObject {
public:
  CommandDockCloseWatch(QDockWidget& dock, std::function<void()> closed)
      : QObject(&dock), m_closed(std::move(closed)) {
    dock.installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Close && m_closed) {
      m_closed();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> m_closed;
};

} // namespace

void MainWindow::watchCommandDock(QDockWidget& dock) {
  m_commandDock = &dock;
  const auto chosen = [this] {
    if (m_commandDockRevealed) {
      m_commandDockRevealed = false;
      qInfo().noquote() << QStringLiteral("Command dock: left as chosen during the command");
    }
  };
  // View › Panels › Command and the window's menu of its panels toggle it
  // with its own action.
  connect(dock.toggleViewAction(), &QAction::triggered, this, chosen);
  new CommandDockCloseWatch(dock, chosen);
}

void MainWindow::revealCommandDock(const QString& command) {
  // The Floating layout's card follows its page (updateCommandCard); the
  // AppKit frontend has its inspector.
  if (m_commandDock == nullptr || m_floating != nullptr || m_nativeUi) {
    return;
  }
  QDockWidget* dock = m_commandDock;
  if (!dock->isHidden()) {
    // Tabbed behind another dock: its tab to the front. Shown already, so
    // it stays shown after the command.
    if (!dock->isFloating() && !tabifiedDockWidgets(dock).isEmpty()) {
      dock->raise();
    }
    return;
  }
  // Where it was and at its size: the window keeps a hidden dock's place.
  dock->show();
  if (!dock->isFloating() && !tabifiedDockWidgets(dock).isEmpty()) {
    dock->raise();
  }
  m_commandDockRevealed = true;
  qInfo().noquote() << QStringLiteral("Command dock: shown for the %1 panel").arg(command);
}

void MainWindow::endCommandDockReveal() {
  if (!std::exchange(m_commandDockRevealed, false) || m_commandDock == nullptr) {
    return;
  }
  // Hidden meanwhile by something else (a drawing, the Render workspace):
  // theirs to show again.
  if (m_commandDock->isHidden()) {
    return;
  }
  m_commandDock->hide();
  qInfo().noquote() << QStringLiteral("Command dock: hidden again after the command");
}

} // namespace mitcad
