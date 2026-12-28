// SPDX-License-Identifier: MIT
// Panel layouts and design tags (mitcad#3634, GitHub mitcad/Mitcad#1232,
// app/COMMANDS.md "Panel layouts and design tags"): the default captured
// panel layout given to new designs and to saved ones without their own
// arrangement, a saved design's own arrangement kept as it closes, its
// floating docks hidden with its tab and under the active design's, and its
// tag color on its tab and its floating docks.
#include "MainWindow.hpp"

#include <QAction>
#include <QDockWidget>
#include <QFileInfo>
#include <QPalette>
#include <QScopeGuard>
#include <QSettings>
#include <QSignalBlocker>
#include <QtLogging>

#include <utility>
#include <vector>

#include "DocumentFrame.hpp"
#include "browser/BrowserController.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/DesignTags.hpp"
#include "framework/DockState.hpp"
#include "framework/FloatingPanelWindow.hpp"
#include "framework/PanelLayouts.hpp"
#include "framework/SettingsTransfer.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

QList<QDockWidget*> docksOf(const QMainWindow& window) {
  return window.findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly);
}

} // namespace

void MainWindow::setDockShownQuietly(QDockWidget* dock, bool shown) {
  if (dock == nullptr || dock->isHidden() == !shown) {
    return;
  }
  QAction* toggle = dock->toggleViewAction();
  const QSignalBlocker blocker(toggle);
  if (shown) {
    placeWhereLastShown(dock); // mitcad#6947
  }
  dock->setVisible(shown);
}

bool MainWindow::applyDefaultPanelLayout(bool first) {
  if (!keepsDockArrangement()) {
    return false;
  }
  QSettings settings;
  // An imported arrangement waits for the first window of the next start
  // (mitcad#3258): restoreDockArrangement takes it, as before.
  if (first && settings.value(QLatin1String(kDockLayoutImportedKey)).toBool()) {
    return false;
  }
  const PanelLayout chosen = defaultPanelLayout(settings);
  if (!chosen.valid()) {
    return false;
  }
  // The default arrangement for Restore Default Layout, as the window made
  // its docks, before any other is given to them.
  captureDefaultDocks();
  const auto placeTimeline = qScopeGuard([this] { applyTimelinePresentation(); });
  // Its floating docks float in every window: two windows' panels on one
  // another give the active design's precedence (coverFloatingPanels).
  if (!applyKeptDocks(chosen.kept, true, QStringLiteral("Panel layout '%1'").arg(chosen.name))) {
    return false;
  }
  m_freshPanelLayout = true;
  return true;
}

DesignPanelLayout MainWindow::capturePanelLayout() {
  DesignPanelLayout captured;
  if (!keepsDockArrangement()) {
    return captured;
  }
  const QStringList shownOutside = docksShownOutside();
  captured.kept = dockStateOf(*this, dockArrangementLeftOut(), shownOutside);
  captured.shapes = dockShapesOf(*this, dockArrangementLeftOut(), shownOutside);
  qInfo().noquote() << QStringLiteral("Panel layout captured: %1")
                           .arg(dockArrangementDescription(*this, captured.kept.docks));
  return captured;
}

bool MainWindow::applyPanelLayout(const PanelLayout& layout) {
  if (!keepsDockArrangement() || !layout.valid()) {
    return false;
  }
  captureDefaultDocks();
  // Nothing of the arrangement before waits for a tab or the active
  // design's panels any more.
  m_pageHiddenDocks.clear();
  m_pageHiddenFrames.clear();
  m_coveredDocks.clear();
  m_coveredFrames.clear();
  const QList<QDockWidget*> docks = docksOf(*this);
  // The docks' show and hide while they are arranged are no choice of the
  // user's (as Restore Default Layout's).
  std::vector<std::pair<QAction*, bool>> blocked;
  for (QDockWidget* dock : docks) {
    QAction* toggle = dock->toggleViewAction();
    blocked.emplace_back(toggle, toggle->blockSignals(true));
  }
  const bool restored = applyKeptDocks(layout.kept, true, QStringLiteral("Panel layout '%1'").arg(layout.name));
  if (restored) {
    hideDocksBehindPage(docks);
  }
  for (const auto& [toggle, was] : blocked) {
    toggle->blockSignals(was);
  }
  if (!restored) {
    return false;
  }
  applyTimelinePresentation();
  updateDesignCue();
  // A design whose tab is not shown keeps its floating docks out of sight.
  if (!m_pagePanelsShown) {
    m_pagePanelsShown = true;
    setPagePanelsShown(false);
  }
  return true;
}

void MainWindow::setDesignTag(int tag) {
  m_designTag = tag;
  updateDesignCue();
}

void MainWindow::setDesignTagOverride(const QColor& color) {
  m_designTagOverride = color.isValid() ? color : QColor();
  // A saved design keeps it at once, also should MitCad not end well.
  if (!m_filePath.isEmpty()) {
    QSettings settings;
    saveDesignTabColor(settings, m_filePath, m_designTagOverride);
  }
  qInfo().noquote() << QStringLiteral("Design tab color: %1 %2")
                           .arg(m_designTagOverride.isValid() ? QStringLiteral("chosen") : QStringLiteral("automatic"),
                                designDotDescription());
  updateDesignCue();
}

QColor MainWindow::designDotColor(const QPalette& palette) const {
  return mitcad::designDotColor(m_designTag, m_designTagOverride, palette);
}

QString MainWindow::designDotDescription() const { return mitcad::designDotDescription(m_designTag, m_designTagOverride); }

QString MainWindow::designCueName() const {
  if (const QString community = communityTabTitle(); !community.isEmpty()) {
    return community;
  }
  return m_filePath.isEmpty() ? documentTitleName() : QFileInfo(m_filePath).completeBaseName();
}

void MainWindow::updateDesignCue() {
  m_designCueShownName = designCueName();
  logname::remember(logname::Kind::Design, m_designCueShownName);
  // The Parameters window shows its design's dot and name too (mitcad#5185,
  // mitcad#6769).
  if (m_controller != nullptr) {
    m_controller->setDesignCue(m_designCueShownName, m_designTag, m_designTagOverride);
  }
  if (m_nativeUi) {
    return;
  }
  if (m_floating == nullptr) {
    const QString& name = m_designCueShownName;
    QStringList floating;
    for (QDockWidget* dock : docksOf(*this)) {
      // Floated or docked again: its title follows.
      if (!dock->property("mitcadDesignCueWatched").toBool()) {
        dock->setProperty("mitcadDesignCueWatched", true);
        connect(dock, &QDockWidget::topLevelChanged, this, [this] { updateDesignCue(); });
      }
      dock->setProperty(kDesignNameProperty, name);
      dock->setProperty(kDesignTagProperty, m_designTag);
      dock->setProperty(kDesignColorProperty, m_designTagOverride);
      // The panel's own title: the one it had before this set one, or a new
      // one set since (a tutorial's pane names its tutorial).
      const QString current = dock->windowTitle();
      QString plain = dock->property("mitcadPanelTitle").toString();
      if (plain.isEmpty() || current != dock->property("mitcadPanelCueTitle").toString()) {
        plain = current;
      }
      dock->setProperty("mitcadPanelTitle", plain);
      // Framed panels show the design cue separately inside the window.
      const bool combinedTitle = dock->isFloating() && !FloatingPanelWindow::installedOn(dock) && !name.isEmpty();
      // "Projects — Bracket" (designCueTitle).
      const QString wanted = combinedTitle ? designCueTitle(plain, name) : plain;
      dock->setProperty("mitcadPanelCueTitle", wanted);
      if (current != wanted) {
        dock->setWindowTitle(wanted);
        // Its View › Panels entry keeps the panel's own name (Qt gives it
        // the dock's title).
        dock->toggleViewAction()->setText(plain);
      }
      if (QWidget* title = dock->titleBarWidget()) {
        title->update();
      }
      if (dock->isFloating()) {
        floating << dock->objectName();
      }
    }
    const QString line = QStringLiteral("Design cue: '%1' %2; floating: %3")
                             .arg(logname::design(name), designDotDescription(),
                                  floating.isEmpty() ? QStringLiteral("none") : floating.join(QStringLiteral(", ")));
    if (line != m_loggedDesignCue) {
      m_loggedDesignCue = line;
      qInfo().noquote() << line;
    }
  }
  if (DocumentFrame* frame = DocumentFrame::containing(this)) {
    frame->documentCueChanged(this);
  }
}

void MainWindow::rememberDesignPanelLayout() {
  if (m_nativeUi || m_noDesign || m_filePath.isEmpty()) {
    return;
  }
  QSettings settings;
  saveDesignTabColor(settings, m_filePath, m_designTagOverride);
  if (!keepsDockArrangement()) {
    return;
  }
  // With no default the Docked layout's own behavior stands: no design
  // keeps an arrangement of its own.
  const PanelLayout chosen = defaultPanelLayout(settings);
  if (!chosen.valid()) {
    return;
  }
  const QStringList shownOutside = docksShownOutside();
  const DockShapes shapes = dockShapesOf(*this, dockArrangementLeftOut(), shownOutside);
  const QString name = QFileInfo(m_filePath).fileName();
  if (sameDockShapes(shapes, chosen.shapes)) {
    const bool had = savedDesignPanelLayout(settings, m_filePath).valid();
    forgetDesignPanelLayout(settings, m_filePath);
    qInfo().noquote() << QStringLiteral("Design panel layout: %1 as the default '%2'%3")
                             .arg(logname::file(name), chosen.name,
                                  had ? QStringLiteral(", its own forgotten") : QString());
    return;
  }
  const KeptDockState kept = dockStateOf(*this, dockArrangementLeftOut(), shownOutside);
  saveDesignPanelLayout(settings, m_filePath, kept, shapes);
  qInfo().noquote() << QStringLiteral("Design panel layout kept: %1: %2")
                           .arg(logname::file(name), dockArrangementDescription(*this, kept.docks));
}

void MainWindow::designPanelLayoutOpened(const QString& previous) {
  if (m_nativeUi) {
    return;
  }
  // The same file read again keeps its window as it is.
  if (!previous.isEmpty() && designSettingsKey(previous) == designSettingsKey(m_filePath)) {
    return;
  }
  // Its tab color: a saved design's own, else its tag's.
  m_designTagOverride = savedDesignTabColor(QSettings(), m_filePath);
  updateDesignCue();
  const bool fresh = std::exchange(m_freshPanelLayout, false);
  // Under the Start page (the last design closed, the untitled design
  // started again in new units) nothing is arranged.
  if (!keepsDockArrangement() || m_keepStartPage) {
    return;
  }
  QSettings settings;
  const DesignPanelLayout own = savedDesignPanelLayout(settings, m_filePath);
  if (own.valid()) {
    PanelLayout layout;
    layout.id = QStringLiteral("design");
    layout.name = QFileInfo(m_filePath).fileName();
    layout.kept = own.kept;
    layout.shapes = own.shapes;
    qInfo().noquote() << QStringLiteral("Design panel layout: %1 opens with its own").arg(layout.name);
    applyPanelLayout(layout);
    return;
  }
  // A new window took the default already, before its first design came.
  if (fresh) {
    return;
  }
  const PanelLayout chosen = defaultPanelLayout(settings);
  if (chosen.valid()) {
    applyPanelLayout(chosen);
  }
}

void MainWindow::setPagePanelsShown(bool shown) {
  if (m_nativeUi || m_floating != nullptr || shown == m_pagePanelsShown) {
    return;
  }
  m_pagePanelsShown = shown;
  if (!shown) {
    for (QDockWidget* dock : docksOf(*this)) {
      if (!dock->isFloating() || dock->isHidden() || dock->objectName().isEmpty()) {
        continue;
      }
      m_pageHiddenFrames.insert(dock->objectName(), dock->geometry());
      m_pageHiddenDocks << dock->objectName();
      setDockShownQuietly(dock, false);
    }
    if (!m_pageHiddenDocks.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Floating panels hidden with their design: %1")
                               .arg(m_pageHiddenDocks.join(QStringLiteral(", ")));
    }
    return;
  }
  const QStringList names = std::exchange(m_pageHiddenDocks, {});
  const QHash<QString, QRect> frames = std::exchange(m_pageHiddenFrames, {});
  QStringList shownAgain;
  for (const QString& name : names) {
    auto* dock = findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || !dock->isFloating() || m_coveredDocks.contains(name)) {
      continue;
    }
    // At the place it had: the system may have moved it while hidden.
    if (const QRect frame = frames.value(name); frame.isValid()) {
      dock->setGeometry(frame);
    }
    setDockShownQuietly(dock, true);
    dock->raise();
    shownAgain << name;
  }
  if (!shownAgain.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Floating panels shown with their design: %1")
                             .arg(shownAgain.join(QStringLiteral(", ")));
  }
}

QList<QRect> MainWindow::shownFloatingPanelFrames() const {
  QList<QRect> frames;
  if (m_nativeUi || m_floating != nullptr) {
    return frames;
  }
  for (const QDockWidget* dock : docksOf(*this)) {
    if (dock->isFloating() && dock->isVisible()) {
      frames << dock->frameGeometry();
    }
  }
  return frames;
}

void MainWindow::coverFloatingPanels(const QList<QRect>& frames) {
  if (m_nativeUi || m_floating != nullptr) {
    return;
  }
  QStringList covered;
  QStringList newly;
  QStringList freed;
  // Those covered before that no longer lie under the active design's:
  // shown again where they were, where their design's tab is shown.
  for (const QString& name : std::as_const(m_coveredDocks)) {
    auto* dock = findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || !dock->isFloating()) {
      m_coveredFrames.remove(name);
      continue;
    }
    const QRect frame = m_coveredFrames.value(name);
    if (floatingFrameCovered(frame, frames)) {
      covered << name;
      continue;
    }
    m_coveredFrames.remove(name);
    if (m_pagePanelsShown) {
      setDockShownQuietly(dock, true);
      freed << name;
    } else if (!m_pageHiddenDocks.contains(name)) {
      m_pageHiddenDocks << name;
      m_pageHiddenFrames.insert(name, dock->geometry());
    }
  }
  // Those shown that lie under one of them: hidden, the active design's
  // in sight.
  for (QDockWidget* dock : docksOf(*this)) {
    const QString name = dock->objectName();
    if (name.isEmpty() || !dock->isFloating() || dock->isHidden() || covered.contains(name)) {
      continue;
    }
    if (floatingFrameCovered(dock->frameGeometry(), frames)) {
      m_coveredFrames.insert(name, dock->frameGeometry());
      setDockShownQuietly(dock, false);
      covered << name;
      newly << name;
    }
  }
  // One hidden for good while covered (keepDockHidden) keeps its frame in
  // m_coveredFrames until this design is the active one again: shown again
  // before that, it stays covered and the next call here weighs its place
  // (showDocksAgain, mitcad#4494).
  m_coveredDocks = covered;
  if (!newly.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Floating panels covered by the active design's: %1 (%2)")
                             .arg(newly.join(QStringLiteral(", ")), logname::design(designCueName()));
  }
  if (!freed.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Floating panels uncovered: %1 (%2)")
                             .arg(freed.join(QStringLiteral(", ")), logname::design(designCueName()));
  }
}

void MainWindow::uncoverFloatingPanels() {
  if (m_nativeUi || m_floating != nullptr) {
    return;
  }
  QStringList freed;
  for (const QString& name : std::exchange(m_coveredDocks, {})) {
    auto* dock = findChild<QDockWidget*>(name, Qt::FindDirectChildrenOnly);
    if (dock == nullptr || !dock->isFloating()) {
      continue;
    }
    if (!m_pagePanelsShown) {
      if (!m_pageHiddenDocks.contains(name)) {
        m_pageHiddenDocks << name;
        m_pageHiddenFrames.insert(name, dock->geometry());
      }
      continue;
    }
    setDockShownQuietly(dock, true);
    freed << name;
  }
  m_coveredFrames.clear();
  // The active design's floating panels over the others'.
  for (QDockWidget* dock : docksOf(*this)) {
    if (dock->isFloating() && dock->isVisible()) {
      dock->raise();
    }
  }
  if (!freed.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Floating panels uncovered: %1 (%2)")
                             .arg(freed.join(QStringLiteral(", ")), logname::design(designCueName()));
  }
}

} // namespace mitcad
