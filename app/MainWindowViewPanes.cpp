// SPDX-License-Identifier: MIT
// Multiple Viewports in the main window (mitcad#7663,
// app/command-notes/multiple-viewports.md): the area the 3D view stands in
// (view/ViewPanes.hpp), View › Multiple Viewports and Next Viewport while a
// 3D sketch is edited, and the sketch's overlay over each pane.

#include "MainWindow.hpp"

#include <vector>

#include <QAction>
#include <QtLogging>

#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "sketch/Sketch3dController.hpp"
#include "view/ViewController.hpp"
#include "view/ViewPanes.hpp"

namespace mitcad {
namespace {

const QString kMultipleViewports = QStringLiteral("view.multiple_viewports");
const QString kNextViewport = QStringLiteral("view.next_viewport");

} // namespace

void MainWindow::setUpViewPanes() {
  m_viewPanes = new ViewPanes(*m_viewer, this);
  connect(m_viewPanes, &ViewPanes::activeChanged, this, [this] {
    if (m_sketch3d != nullptr) {
      m_sketch3d->paneChanged();
    }
    if (m_viewController != nullptr) {
      m_viewController->viewPanesChanged();
    }
  });
}

void MainWindow::registerViewPaneCommands() {
  const auto editing3d = [this] { return m_sketch3d != nullptr && m_sketch3d->isActive(); };
  CommandDef panes;
  panes.id = kMultipleViewports;
  panes.name = tr("Multiple Viewports");
  panes.icon = QStringLiteral("multiple-viewports");
  panes.kind = CommandDef::Kind::Action;
  panes.mode = CommandDef::Mode::Any;
  panes.duringCommands = true; // also with Move/Copy's panel open
  panes.tooltip = tr("Shows the 3D sketch from the top, front, right and an isometric corner at once");
  panes.keywords = {QStringLiteral("view"), QStringLiteral("viewport"), QStringLiteral("split"),
                    QStringLiteral("four views"), QStringLiteral("quad"), QStringLiteral("3d sketch")};
  panes.enabled = [this, editing3d] { return m_viewPanes != nullptr && editing3d(); };
  panes.disabledReason = [] { return tr("only while a 3D sketch is edited"); };
  panes.run = [this] {
    setMultipleViewports(m_viewPanes != nullptr && !m_viewPanes->isMultiple());
    updateActions(); // Next Viewport
  };
  m_registry->add(panes);

  // The keyboard's way to another pane, as the pointer's is to enter it.
  CommandDef next;
  next.id = kNextViewport;
  next.name = tr("Next Viewport");
  next.icon = QStringLiteral("next-viewport");
  next.kind = CommandDef::Kind::Action;
  next.mode = CommandDef::Mode::Any;
  next.duringCommands = true;
  next.tooltip = tr("Makes the next of the multiple viewports the active one");
  next.keywords = {QStringLiteral("view"), QStringLiteral("viewport"), QStringLiteral("pane"),
                   QStringLiteral("3d sketch")};
  next.enabled = [this] { return m_viewPanes != nullptr && m_viewPanes->isMultiple(); };
  next.disabledReason = [] { return tr("only while Multiple Viewports is on"); };
  next.run = [this] {
    if (m_viewPanes != nullptr && m_viewPanes->isMultiple()) {
      m_viewPanes->activate((m_viewPanes->activePane() + 1) % ViewPanes::kPanes, QStringLiteral("Next Viewport"));
    }
  };
  m_registry->add(next);
}

void MainWindow::syncViewPaneCommands() {
  if (QAction* action = m_registry->action(kMultipleViewports)) {
    action->setCheckable(true);
    action->setChecked(m_viewPanes != nullptr && m_viewPanes->isMultiple());
  }
}

void MainWindow::setMultipleViewports(bool on) {
  if (m_viewPanes == nullptr) {
    return;
  }
  if (on != m_viewPanes->isMultiple() && (!on || (m_sketch3d != nullptr && m_sketch3d->isActive()))) {
    if (on) {
      m_viewPanes->open();
    } else {
      m_viewPanes->close();
    }
    if (m_sketch3d != nullptr) {
      m_sketch3d->setPanes(on ? m_viewPanes->panes() : std::vector<sketch::Sketch3dPane*>());
    }
  }
  if (m_viewController != nullptr) {
    m_viewController->viewPanesChanged();
  }
  syncViewPaneCommands(); // the click has turned the check already
}

} // namespace mitcad
