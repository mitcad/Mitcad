// SPDX-License-Identifier: MIT
// The Docked layout's docks kept between starts (mitcad#2070, GitHub
// mitcad/Mitcad#451, framework/DockState.hpp): saved at quit beside the
// window's place, restored in the first window of the next start, the
// arrangement of the window it opens from in a new window, its floating
// docks at their places (mitcad#3900), and the
// default arrangement again with Restore Default Layout. The model's docks
// hidden while a drawing is open (mitcad#2082).
#include "MainWindow.hpp"
#include "WindowManager.hpp"

#include <QAction>
#include <QDockWidget>
#include <QScopeGuard>
#include <QSettings>
#include <QSignalBlocker>
#include <QtLogging>

#include <algorithm>
#include <utility>
#include <vector>

#include "browser/BrowserController.hpp"
#include "browser/ConfigurationBar.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DockLayoutTransfer.hpp"
#include "framework/DockState.hpp"
#include "framework/PanelLayouts.hpp"
#include "framework/SettingsTransfer.hpp"
#include "framework/TestSync.hpp"
#include "framework/WindowPlace.hpp"
#include "render/RenderWorkspace.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

bool MainWindow::keepsDockArrangement() const {
  return !m_nativeUi && m_floating == nullptr && chromeStyle() == ChromeStyle::Docked &&
         findChild<QDockWidget*>(QStringLiteral("browserDock"), Qt::FindDirectChildrenOnly) != nullptr;
}

QStringList MainWindow::dockArrangementLeftOut() const {
  // The Render workspace's docks open at their own areas (mitcad#2013).
  QStringList names;
  for (const QDockWidget* dock : m_renderDocks) {
    names << dock->objectName();
  }
  // So does a tutorial's pane, while its tutorial is open (mitcad#2012).
  names << QStringLiteral("tutorialDock");
  // And the Drawings dock, while a drawing is open (mitcad#2620).
  names << QStringLiteral("drawingsDock");
  // And CAM Simulate's player: shown by Simulate only, for the design that
  // has the run, never by a kept or default arrangement (mitcad#4343).
  names << QStringLiteral("camPlayerDock");
  // And Test Flight's panel, for its flight only (mitcad#6077).
  names << QStringLiteral("testFlightDock");
  // And a drop study's player, with its results only (mitcad#7011).
  names << QStringLiteral("dropPlayerDock");
  return names;
}

void MainWindow::captureDefaultDocks() {
  // The docks all exist: from here on a floating one keeps its place while
  // it is hidden (mitcad#6947).
  for (QDockWidget* dock : findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    rememberPlaceWhileHidden(dock);
  }
  if (!m_defaultDockState.isEmpty()) {
    return;
  }
  for (QDockWidget* dock : findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    m_defaultDockAreas.insert(dock->objectName(), dockWidgetArea(dock));
  }
  // Taken before the window is first laid out: the state has no sizes of
  // the dock areas then, and restored it gives them their size hints, as a
  // new window has them.
  m_defaultDockState = saveState(kDockStateVersion);
}

QStringList MainWindow::docksShownOutside() const {
  // The docks the Start page, the Render workspace or a drawing hid are
  // kept as the user had them outside those pages.
  QStringList shownOutside = m_startHiddenDocks;
  // So are the floating docks hidden while another design's tab is shown,
  // or under the active design's floating docks (mitcad#3634).
  for (const QStringList* list :
       {&m_renderHiddenDocks, &m_drawingHiddenDocks, &m_pageHiddenDocks, &m_coveredDocks}) {
    for (const QString& name : *list) {
      if (!shownOutside.contains(name)) {
        shownOutside << name;
      }
    }
  }
  return shownOutside;
}

void MainWindow::saveDockArrangement() {
  if (!keepsDockArrangement()) {
    return;
  }
  QSettings settings;
  // An imported arrangement waits for the next start (mitcad#3258): this
  // window's is not kept over it.
  if (settings.value(QLatin1String(kDockLayoutImportedKey)).toBool()) {
    qInfo().noquote() << QStringLiteral("Dock state not saved: the imported arrangement waits for the next start");
    return;
  }
  const QStringList shownOutside = docksShownOutside();
  const KeptDockState kept = dockStateOf(*this, dockArrangementLeftOut(), shownOutside);
  saveDockState(settings, kept);
  // Beside it, as Export Settings carries it.
  savePortableDockLayout(settings,
                         portableDockLayoutOf(*this, dockArrangementLeftOut(), shownOutside, m_defaultDockAreas));
  QString detail = dockArrangementDescription(*this, kept.docks);
  if (!kept.shown.isEmpty()) {
    detail += QStringLiteral("; shown at the next start: %1").arg(kept.shown.join(QStringLiteral(", ")));
  }
  qInfo().noquote() << QStringLiteral("Dock state saved: %1").arg(detail);
}

void MainWindow::restoreDockArrangement(bool first, MainWindow* from) {
  if (!keepsDockArrangement()) {
    return;
  }
  // The timeline's dock where Preferences › Display › Timeline puts it,
  // whatever arrangement came (mitcad#2427), after the default arrangement
  // was taken with it at the bottom.
  const auto placeTimeline = qScopeGuard([this] { applyTimelinePresentation(); });
  // The default arrangement for Restore Default Layout, as the window made
  // its docks.
  captureDefaultDocks();
  // The Projects panel as its own setting has it (View › Projects,
  // mitcad#2082), whatever the kept or imported arrangement shows: the
  // dock's show and hide while the arrangement is applied tick View ›
  // Projects, which applyFollowedDockVisibility reads.
  QAction* projects = m_registry->action(QStringLiteral("view.projects"));
  const bool projectsShown = projects != nullptr && projects->isChecked();
  const auto keepProjectsChoice = [projects, projectsShown] {
    if (projects != nullptr && projects->isChecked() != projectsShown) {
      const QSignalBlocker blocker(projects);
      projects->setChecked(projectsShown);
    }
  };
  // Preferences › Import Settings brought the Docked panels' arrangement
  // (mitcad#3258, framework/DockLayoutTransfer.hpp): the first window of
  // the next start takes it in place of the one kept at quit, which was
  // this computer's arrangement before the import. Each known panel at its
  // side, in its place, shown or hidden; the panels it does not name, or
  // this window has not, as the window made them. Nothing floats.
  if (first) {
    QSettings settings;
    if (settings.value(QLatin1String(kDockLayoutImportedKey)).toBool()) {
      forgetDockState(settings); // the imported mark with it
      const PortableDockLayout imported = savedPortableDockLayout(settings);
      if (!imported.valid()) {
        qInfo().noquote() << QStringLiteral("Dock state imported: no panels named, the default arrangement");
        return;
      }
      const PortableDockRestore placed = applyPortableDockLayout(*this, imported, dockArrangementLeftOut());
      keepProjectsChoice();
      applyFollowedDockVisibility();
      QString detail = placed.placed.join(QStringLiteral(", "));
      if (!placed.absent.isEmpty()) {
        detail += QStringLiteral("; not in this window: %1").arg(placed.absent.join(QStringLiteral(", ")));
      }
      qInfo().noquote() << QStringLiteral("Dock state imported: %1").arg(detail);
      return;
    }
  }
  // Another window takes the arrangement of the window it opens from, as it
  // is now; the first window the one kept at the last quit.
  const bool fromWindow = !first && from != nullptr && from != this && from->keepsDockArrangement();
  // The docks the window it opens from shows count as shown, also those its
  // page (Start, Render, a drawing) hides and the floating ones its tab hid
  // as this window's tab took its place, or the active design's cover
  // (mitcad#3900, GitHub mitcad/Mitcad#1351): a new design opened beside
  // another has its panels shown, not only ticked off in View › Panels.
  const KeptDockState kept = fromWindow
                                 ? dockStateOf(*from, from->dockArrangementLeftOut(), from->docksShownOutside())
                                 : savedDockState(QSettings());
  if (!kept.valid()) {
    qInfo().noquote() << QStringLiteral("Dock state: none saved, the default arrangement");
    return;
  }
  // Its floating docks float where the other window's are, on a second
  // monitor too (mitcad#3900): the active design's panels in sight, the
  // other design's hidden with its tab or under them (setPagePanelsShown,
  // coverFloatingPanels, mitcad#3634). One whose place is no longer wholly
  // on a connected screen is docked, as at a start.
  applyKeptDocks(kept, first || fromWindow, QStringLiteral("Dock state"));
}

bool MainWindow::applyKeptDocks(const KeptDockState& kept, bool keepFloating, const QString& label) {
  // The Projects panel as its own setting has it (View › Projects,
  // mitcad#2082), whatever the arrangement shows: the dock's show and hide
  // while it is applied tick View › Projects, which
  // applyFollowedDockVisibility reads.
  QAction* projects = m_registry->action(QStringLiteral("view.projects"));
  const bool projectsShown = projects != nullptr && projects->isChecked();
  const DockRestore result =
      restoreDockState(*this, kept, m_defaultDockAreas, dockArrangementLeftOut(), keepFloating);
  if (projects != nullptr && projects->isChecked() != projectsShown) {
    const QSignalBlocker blocker(projects);
    projects->setChecked(projectsShown);
  }
  if (!result.restored) {
    qInfo().noquote() << QStringLiteral("%1 ignored: %2; the default arrangement").arg(label, result.ignored);
    return false;
  }
  m_dockStateRestored = true;
  applyFollowedDockVisibility();
  if (!result.misplaced.isEmpty()) {
    // Where Qt left a dock its state does not name elsewhere than at its own
    // area: moved there once the window has shown (not before, see
    // restoreDockState).
    const QStringList names = result.misplaced;
    TestSync::singleShot(500, this, [this, names] {
      if (isVisible()) {
        placeDocksAtTheirAreas(*this, names, m_defaultDockAreas);
        qInfo().noquote() << QStringLiteral("Dock state: %1 back at their own areas").arg(names.join(QStringLiteral(", ")));
      }
    });
  }
  QString detail = dockArrangementDescription(*this, kept.docks);
  for (const QString& docked : result.docked) {
    detail += QStringLiteral(", ") + docked;
  }
  qInfo().noquote() << QStringLiteral("%1 restored: %2").arg(label, detail);
  if (keepFloating && !result.docked.isEmpty()) {
    // Why they docked (mitcad#6947): the screens as they are now and the
    // places that were kept.
    QStringList screens;
    for (const ScreenArea& area : connectedScreenAreas()) {
      screens << QStringLiteral("%1 %2,%3 %4x%5")
                     .arg(area.name)
                     .arg(area.available.x())
                     .arg(area.available.y())
                     .arg(area.available.width())
                     .arg(area.available.height());
    }
    QStringList places;
    for (auto it = kept.floating.cbegin(); it != kept.floating.cend(); ++it) {
      places << QStringLiteral("%1 %2,%3 %4x%5 on %6")
                    .arg(it.key())
                    .arg(it->frame.x())
                    .arg(it->frame.y())
                    .arg(it->frame.width())
                    .arg(it->frame.height())
                    .arg(it->screen);
    }
    qInfo().noquote() << QStringLiteral("%1: the screens %2; the kept places %3")
                             .arg(label, screens.join(QStringLiteral(", ")), places.join(QStringLiteral(", ")));
  }
  return true;
}

void MainWindow::keepDockLayoutForExport() {
  if (!keepsDockArrangement()) {
    return;
  }
  QSettings settings;
  if (settings.value(QLatin1String(kDockLayoutImportedKey)).toBool()) {
    return;
  }
  const PortableDockLayout layout =
      portableDockLayoutOf(*this, dockArrangementLeftOut(), docksShownOutside(), m_defaultDockAreas);
  savePortableDockLayout(settings, layout);
  qInfo().noquote() << QStringLiteral("Dock layout kept for the export: %1").arg(portableDockLayoutDescription(layout));
}

void MainWindow::applyFollowedDockVisibility() {
  // Shown while the design has options or rows (mitcad#1020).
  if (auto* dock = qobject_cast<QDockWidget*>(m_configurationContainer)) {
    const ConfigurationBar* bar = m_controller != nullptr ? m_controller->configurationBar() : nullptr;
    dock->setVisible(bar != nullptr && bar->isPresent());
  }
  // As View › Projects is checked: projects/panel (mitcad#145).
  if (auto* dock = qobject_cast<QDockWidget*>(m_projectsContainer)) {
    const QAction* action = m_registry->action(QStringLiteral("view.projects"));
    dock->setVisible(action != nullptr && action->isChecked());
  }
  // As MANAGE › Favorite Parameters is checked (mitcad#2203), but for
  // while the Configuration panel shows the design's form (mitcad#2691).
  if (auto* dock = qobject_cast<QDockWidget*>(m_favoriteParametersContainer.data())) {
    dock->setVisible(m_favoriteParametersShown && !m_configurationShowsForm);
  }
  // View › Chat checked as the Chat dock is shown.
  if (auto* dock = qobject_cast<QDockWidget*>(m_chatContainer.data())) {
    if (QAction* action = m_registry->action(QStringLiteral("view.chat"))) {
      action->setChecked(!dock->isHidden());
    }
  }
  // The toolbar as the Start page has it, whatever the kept state says of
  // it (mitcad#2082: kept while the page hid it).
  updateStartToolbar();
}

void MainWindow::restoreDefaultDocks() {
  if (!keepsDockArrangement() || m_defaultDockState.isEmpty()) {
    return;
  }
  auto* chat = qobject_cast<QDockWidget*>(m_chatContainer.data());
  const bool chatShown = chat != nullptr && !chat->isHidden();
  // Nothing floats in the default arrangement: no floating dock waits for
  // its design's tab or for the active design's to move (mitcad#3634).
  m_pageHiddenDocks.clear();
  m_pageHiddenFrames.clear();
  m_coveredDocks.clear();
  m_coveredFrames.clear();
  const QList<QDockWidget*> docks = findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly);
  // The docks' own show and hide while they are arranged are no choice of
  // the user's: their close buttons' handlers (View › Projects remembered,
  // View › Chat) do not run meanwhile.
  std::vector<std::pair<QAction*, bool>> blocked;
  for (QDockWidget* dock : docks) {
    QAction* toggle = dock->toggleViewAction();
    blocked.emplace_back(toggle, toggle->blockSignals(true));
  }
  const bool restored = restoreState(m_defaultDockState, kDockStateVersion);
  if (restored) {
    for (QDockWidget* dock : docks) {
      if (dock->isFloating()) {
        dock->setFloating(false);
      }
    }
    // The Chat panel stays as View › Chat has it; the panels that follow the
    // design and View › Projects as they say.
    if (chat != nullptr) {
      chat->setVisible(chatShown);
    }
    applyFollowedDockVisibility();
    hideDocksBehindPage(docks);
  }
  for (const auto& [toggle, was] : blocked) {
    toggle->blockSignals(was);
  }
  if (!restored) {
    qWarning().noquote() << QStringLiteral("Dock state: the default arrangement did not restore");
    return;
  }
  // The timeline's dock where Preferences › Display › Timeline puts it
  // (mitcad#2427): the default arrangement has it at the bottom.
  applyTimelinePresentation();
  QStringList names;
  for (const QDockWidget* dock : docks) {
    if (!m_renderDocks.contains(dock)) {
      names << dock->objectName();
    }
  }
  qInfo().noquote() << QStringLiteral("Dock state: the default arrangement restored: %1")
                           .arg(dockArrangementDescription(*this, names));
  // The view moved: its layout logged again for the UI tests.
  if (m_loggedWindowSize.isValid()) {
    TestSync::singleShot(0, this, [this] { logLayout(); });
  }
}

void MainWindow::hideDocksBehindPage(const QList<QDockWidget*>& docks) {
  // The page in front keeps the view to itself: the docks the arrangement
  // shows are hidden behind it, and come back when it closes.
  if (startPageShown()) {
    m_startHiddenDocks.clear();
    for (QDockWidget* dock : docks) {
      if (!dock->isHidden()) {
        m_startHiddenDocks << dock->objectName();
        dock->hide();
      }
    }
  } else if (m_renderWorkspace != nullptr && m_renderWorkspace->isOpen()) {
    // The Chat panel stays in the workspace as View › Chat has it
    // (mitcad#3645).
    auto* chat = qobject_cast<QDockWidget*>(m_chatContainer.data());
    m_renderHiddenDocks.clear();
    for (QDockWidget* dock : docks) {
      if (m_renderDocks.contains(dock)) {
        dock->show();
      } else if (!dock->isHidden() && dock != chat) {
        m_renderHiddenDocks << dock->objectName();
        dock->hide();
      }
    }
  } else if (m_drawingDocksHidden) {
    // The drawing keeps the model's docks the arrangement shows.
    m_drawingHiddenDocks.clear();
    for (QDockWidget* dock : docks) {
      if (drawingHiddenDockNames().contains(dock->objectName()) && !dock->isHidden()) {
        m_drawingHiddenDocks << dock->objectName();
        dock->hide();
      }
    }
    // Its Drawings dock stays (mitcad#2620).
    if (m_drawingsDock != nullptr) {
      m_drawingsDock->show();
    }
  }
}

QStringList MainWindow::drawingHiddenDockNames() {
  return {QStringLiteral("commandDock"), QStringLiteral("timelineDock"), QStringLiteral("projectsDock"),
          QStringLiteral("configurationDock"), QStringLiteral("favoriteParametersDock")};
}

void MainWindow::updateDrawingDocks(bool open) {
  // The Floating layout shows the Drawings card alone (showOnlyCards);
  // another drawing opened over one keeps the docks as they are.
  if (m_nativeUi || m_floating != nullptr) {
    return;
  }
  // The Drawings dock (mitcad#2620): the drawings, their sheets and the
  // sheets' contents while a drawing is open.
  if (m_drawingsDock != nullptr && m_drawingsDock->isHidden() == open) {
    auto* browser = findChild<QDockWidget*>(QStringLiteral("browserDock"), Qt::FindDirectChildrenOnly);
    const bool beside = open && browser != nullptr && !browser->isHidden() && !m_drawingsDock->isFloating() &&
                        dockWidgetArea(m_drawingsDock) == dockWidgetArea(browser);
    // The column keeps the Browser's width: its list's own width would widen
    // it, and the sheet beside it, fitted to the view, would be drawn at
    // another scale than with the Browser alone.
    if (beside) {
      m_drawingsDock->setMaximumWidth(std::max(browser->width(), m_drawingsDock->minimumSizeHint().width()));
    }
    m_drawingsDock->setVisible(open);
    // Two thirds of the column under the Browser, once laid out: the
    // sheets' rows in sight, the Browser's drawings still reachable; then
    // the dock as wide as the user drags it.
    if (beside) {
      TestSync::singleShot(0, this, [this, browser] {
        if (m_drawingsDock == nullptr) {
          return;
        }
        m_drawingsDock->setMaximumWidth(QWIDGETSIZE_MAX);
        if (m_drawingsDock->isHidden() || browser->isHidden() || m_drawingsDock->isFloating() ||
            dockWidgetArea(m_drawingsDock) != dockWidgetArea(browser)) {
          return;
        }
        const int room = browser->height() + m_drawingsDock->height();
        resizeDocks({browser, m_drawingsDock}, {room / 3, room - room / 3}, Qt::Vertical);
      });
    }
  }
  if (open == m_drawingDocksHidden) {
    return;
  }
  m_drawingDocksHidden = open;
  QStringList changed;
  if (open) {
    m_drawingHiddenDocks.clear();
    // As the Start page and the Render workspace hide them: their View ›
    // Panels entries follow, and come back with them.
    for (const QString& name : drawingHiddenDockNames()) {
      auto* dock = findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
      if (dock == nullptr) {
        continue;
      }
      // One the Start page (or Render) still hides is the drawing's to
      // show again, not the page's.
      if (m_startHiddenDocks.removeAll(name) > 0 || m_renderHiddenDocks.removeAll(name) > 0) {
        m_drawingHiddenDocks << name;
        continue;
      }
      if (!dock->isHidden()) {
        dock->hide();
        m_drawingHiddenDocks << name;
      }
    }
    changed = m_drawingHiddenDocks;
    qInfo().noquote() << QStringLiteral("Drawing docks hidden: %1")
                             .arg(changed.isEmpty() ? QStringLiteral("none") : changed.join(QStringLiteral(", ")));
  } else {
    changed.swap(m_drawingHiddenDocks);
    showDocksAgain(changed);
    qInfo().noquote() << QStringLiteral("Drawing docks shown again: %1")
                             .arg(changed.isEmpty() ? QStringLiteral("none") : changed.join(QStringLiteral(", ")));
  }
}

void MainWindow::showDocksAgain(const QStringList& names) {
  const bool start = startPageShown();
  const bool render = m_renderWorkspace != nullptr && m_renderWorkspace->isOpen();
  bool keptCovered = false;
  for (const QString& name : names) {
    auto* dock = findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr) {
      continue;
    }
    QStringList* keeper = nullptr;
    if (m_drawingDocksHidden && drawingHiddenDockNames().contains(name)) {
      keeper = &m_drawingHiddenDocks;
    } else if (start) {
      keeper = &m_startHiddenDocks;
    } else if (render && !m_renderDocks.contains(dock) && dock != m_chatContainer.data()) {
      // The Chat panel shows in the workspace too (mitcad#3645).
      keeper = &m_renderHiddenDocks;
    }
    if (keeper != nullptr) {
      if (!keeper->contains(name)) {
        *keeper << name;
      }
      continue;
    }
    // A floating dock of a design whose tab is not shown waits for its tab,
    // one under the active design's floating panels stays covered
    // (mitcad#4494): the Timeline, the Favorite parameters and the docks a
    // drawing hid go and come with their design as its Browser and Command
    // windows do, one window of each in sight.
    const DockShownAgain where =
        m_nativeUi || m_floating != nullptr
            ? DockShownAgain::Shown
            : dockShownAgain(dock->isFloating(), m_coveredDocks.contains(name) || m_coveredFrames.contains(name),
                             m_pagePanelsShown);
    if (where == DockShownAgain::Covered) {
      if (!m_coveredDocks.contains(name)) {
        m_coveredDocks << name;
      }
      qInfo().noquote() << QStringLiteral("Floating panel kept covered by the active design's: %1 (%2)")
                               .arg(name, logname::design(designCueName()));
      keptCovered = true;
      continue;
    }
    if (where == DockShownAgain::WithTab) {
      if (!m_pageHiddenDocks.contains(name)) {
        m_pageHiddenDocks << name;
      }
      // Its place as its tab hid it, else where it is now.
      if (!m_pageHiddenFrames.contains(name)) {
        m_pageHiddenFrames.insert(name, dock->geometry());
      }
      qInfo().noquote() << QStringLiteral("Floating panel kept hidden with its design: %1 (%2)")
                               .arg(name, logname::design(designCueName()));
      continue;
    }
    // At the place it had: the system may have moved it while hidden.
    placeWhereLastShown(dock);
    dock->show();
  }
  if (keptCovered) {
    // Kept covered as the place was when it was last weighed: the active
    // design's floating panels may have moved away meanwhile (while this one
    // was off). Weighed again once every window has applied the change that
    // showed it (View › Panels › Timeline shows the active design's first),
    // so that one under nothing any more is shown where it was, not only
    // when a window is next activated (mitcad#4544).
    TestSync::singleShot(0, this, [] {
      if (WindowManager* manager = WindowManager::instance()) {
        manager->coverFloatingPanelsAgain();
      }
    });
  }
}

void MainWindow::keepDockHidden(const QString& name) {
  // Hidden for good (its View › Panels entry off): no page, tab or cover
  // shows it again. Its place with its tab or under the active design's is
  // kept, for when it is shown again while they still hide it
  // (showDocksAgain, mitcad#4494).
  m_startHiddenDocks.removeAll(name);
  m_renderHiddenDocks.removeAll(name);
  m_drawingHiddenDocks.removeAll(name);
  m_pageHiddenDocks.removeAll(name);
  m_coveredDocks.removeAll(name);
}

} // namespace mitcad
