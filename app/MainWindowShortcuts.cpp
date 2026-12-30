// SPDX-License-Identifier: MIT
// Keyboard Shortcuts in the window (app/command-notes/keyboard-shortcuts-open.md,
// mitcad#7828, GitHub mitcad/Mitcad#2076): its one editor that stays open
// beside the work, Ctrl-click on a command's button or menu row, and the
// commands that switch the workspace, which have no key until they get one.
#include "MainWindow.hpp"

#include <functional>
#include <utility>

#include <QAction>
#include <QCloseEvent>
#include <QDebug>
#include <QKeySequence>
#include <QMessageBox>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include "WindowManager.hpp"
#include "framework/Command.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DesignWindows.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Ribbon.hpp"
#include "framework/ShortcutBindings.hpp"
#include "framework/ShortcutClick.hpp"
#include "framework/ShortcutDialog.hpp"
#include "platform/MacChrome.hpp"

namespace mitcad {
namespace {

constexpr const char* kWorkspaceCommands[] = {"window.workspace_design", "window.workspace_simulate",
                                              "window.workspace_make", "window.workspace_render",
                                              "window.workspace_drawing"};

bool isModelWorkspace(const QString& workspace) {
  return workspace != QLatin1String("RENDER") && workspace != QLatin1String("DRAWING");
}

} // namespace

// ---------------------------------------------------------------------------
// The editor

ShortcutDialog& MainWindow::shortcutEditor() {
  if (m_shortcutEditor.isNull()) {
    m_shortcutEditor = new ShortcutDialog(*m_registry, [](const QString& key) { return displayName(key); }, this);
    m_shortcutEditor->setAttribute(Qt::WA_DeleteOnClose);
    // It goes and comes with the design's tab, its edits kept.
    markDesignWindow(m_shortcutEditor, QStringLiteral("keyboard shortcuts"));
    connect(m_shortcutEditor, &ShortcutDialog::keysSaved, this, &MainWindow::shortcutsSaved);
    // Deleted once the event loop turns: the next opening is a new one.
    connect(m_shortcutEditor, &QDialog::finished, this, [this] { m_shortcutEditor.clear(); });
  }
  return *m_shortcutEditor;
}

void MainWindow::showShortcutEditor() {
  if (m_shortcutEditor.isNull()) {
    return;
  }
  if (!m_shortcutEditor->isVisible()) {
    showDialog(m_shortcutEditor);
  } else {
    qDebug() << "Keyboard Shortcuts raised";
    if (m_shortcutEditor->isMinimized()) {
      m_shortcutEditor->showNormal();
    }
  }
  m_shortcutEditor->raise();
  m_shortcutEditor->activateWindow();
}

void MainWindow::editShortcuts(const QString& id) {
  const bool open = !m_shortcutEditor.isNull();
  ShortcutDialog& editor = shortcutEditor();
  if (!id.isEmpty()) {
    editor.showCommand(id);
  } else if (!open) {
    // The keys that work where the user is (mitcad#7315); a 3D sketch's
    // drawing tool has keys of its own over the sketch's. One that is open
    // stays as the user left it.
    const bool sketch3dTool = (m_registry->shortcutOverlay() & Sketch3dToolShortcutContext) != 0;
    editor.openAt(sketch3dTool ? unsigned(Sketch3dToolShortcutContext) : m_registry->shortcutContext(),
                  m_ribbon != nullptr ? m_ribbon->currentTab() : QString());
  }
  showShortcutEditor();
}

void MainWindow::editShortcutConflicts(const QKeySequence& key, unsigned context) {
  shortcutEditor().showConflicts(key, context);
  showShortcutEditor();
}

void MainWindow::shortcutsSaved() {
  updateActions(); // refresh the native menu and its effective shortcut list
  if (WindowManager* manager = WindowManager::instance()) {
    // The other designs' windows have actions of their own.
    for (MainWindow* window : manager->windows()) {
      if (window == this) {
        continue;
      }
      window->m_registry->reloadShortcuts();
      window->updateActions();
    }
  }
}

bool MainWindow::settleShortcutEdits() {
  if (m_shortcutEditor.isNull() || !m_shortcutEditor->hasPendingEdits()) {
    return true;
  }
  const auto answer = sheetQuestion(
      this, tr("Unsaved Keyboard Shortcuts"),
      tr("Keyboard Shortcuts has changes that are not saved. Do you want to save them before this window closes?"),
      QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, QMessageBox::Save);
  if (answer == QMessageBox::Discard) {
    qDebug() << "Keyboard Shortcuts: changes discarded with the window";
    return true;
  }
  if (answer != QMessageBox::Save || m_shortcutEditor.isNull()) {
    return false;
  }
  // One that conflicts keeps the window open, its row shown.
  if (!m_shortcutEditor->apply()) {
    showShortcutEditor();
    return false;
  }
  return true;
}

void MainWindow::closeShortcutEditor() {
  if (m_shortcutEditor.isNull()) {
    return;
  }
  ShortcutDialog* editor = m_shortcutEditor.data();
  m_shortcutEditor.clear();
  closeDesignWindow(editor);
  editor->deleteLater();
}

void MainWindow::watchShortcutClicks() {
  ShortcutClick::Hooks hooks;
  hooks.commandOf = [this](const QAction* action) {
    // This window's own: each window has actions of its own.
    const QString name = action->objectName();
    const QString id = name.startsWith(QLatin1String("command_")) ? name.mid(8) : QString();
    return !id.isEmpty() && m_registry->action(id) == action ? id : QString();
  };
  hooks.edit = [this](const QString& id) { editShortcuts(id); };
  (new ShortcutClick(std::move(hooks), this))->install();
  mac::watchMenuClicks();
}

// ---------------------------------------------------------------------------
// The workspaces

void MainWindow::registerWorkspaceCommands() {
  const auto add = [this](const char* id, const QString& name, const char* workspaceKey, const char* icon,
                          const QString& tooltip) {
    const QString workspace = QString::fromLatin1(workspaceKey);
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon); // the selector's
    def.tooltip = tooltip;
    def.keywords = {QStringLiteral("workspace"), QStringLiteral("mode"), QStringLiteral("toolbar")};
    def.kind = CommandDef::Kind::Action;
    // As the selector: beside an open panel and in a drawing, not while
    // sketching.
    def.mode = CommandDef::Mode::Model;
    def.duringCommands = true;
    def.enabled = [this, workspace] { return m_ribbon != nullptr && m_ribbon->offersWorkspace(workspace); };
    def.disabledReason = [this, workspace] { return workspaceMissing(workspace); };
    def.run = [this, workspace] { switchWorkspace(workspace); };
    m_registry->add(def);
  };
  add("window.workspace_design", tr("Switch to Design"), "DESIGN", "extrude",
      tr("Shows the Design workspace's toolbar tabs"));
  add("window.workspace_simulate", tr("Switch to Simulate"), "SIMULATE", "simulate-study",
      tr("Shows the Simulate workspace's toolbar tabs"));
  add("window.workspace_make", tr("Switch to Make"), "MAKE", "print-3d",
      tr("Shows the Make workspace's toolbar tabs"));
  add("window.workspace_render", tr("Switch to Render"), "RENDER", "render-image",
      tr("Shows the Render workspace with the rendered view"));
  add("window.workspace_drawing", tr("Switch to Drawing"), "DRAWING", "drawing",
      tr("Opens the design's drawing, or creates its first one"));
}

QString MainWindow::workspaceMissing(const QString& workspace) const {
  if (m_ribbon == nullptr || m_ribbon->offersWorkspace(workspace)) {
    return QString();
  }
  if (m_ribbon->currentTab() == QLatin1String("START")) {
    return tr("the Start page is shown");
  }
  // Render has no tabs to hide: held back too, a sketch is open.
  return m_ribbon->offersWorkspace(QStringLiteral("RENDER")) ? tr("all of its toolbar tabs are hidden")
                                                             : tr("finish the sketch first");
}

void MainWindow::switchWorkspace(const QString& workspace) {
  if (m_ribbon == nullptr || !m_ribbon->offersWorkspace(workspace)) {
    return;
  }
  if (m_ribbon->hasWorkspaceSelector()) {
    m_ribbon->setWorkspace(workspace); // as its list
    return;
  }
  // Every tab in sight: an open drawing closes, or Render ends, first; then
  // the workspace's tab shown last.
  qDebug().noquote() << QStringLiteral("Workspace chosen without a selector: %1").arg(workspace);
  requestWorkspace(workspace);
  if (isModelWorkspace(workspace) && !drawingOpen()) {
    m_ribbon->showTabOfWorkspace(workspace);
  }
}

void MainWindow::updateWorkspaceActions() {
  if (m_registry == nullptr) {
    return;
  }
  for (const char* id : kWorkspaceCommands) {
    const CommandDef* def = m_registry->find(QString::fromLatin1(id));
    if (def != nullptr) {
      m_registry->updateEnabled(*def, isAvailable(*def));
    }
  }
}

} // namespace mitcad
