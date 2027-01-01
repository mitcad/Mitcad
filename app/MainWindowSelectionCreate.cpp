// SPDX-License-Identifier: MIT
// The selection card's Create row (mitcad#619; app/COMMANDS.md, "What the
// framework does"): up to four CREATE commands that fit the selection,
// Extrude first whenever it applies, as buttons under the selection's
// text and above Autoselect, in the Floating card, the Docked panel and
// the native macOS inspector (which mirrors the idle page's widgets). The
// rule is framework/SelectionCreate.cpp's; here the window gives it the
// commands' definitions and whether they are enabled, and logs the row.
// The Make tab has no row: the Make section takes its place (mitcad#1178).
// Under it, the Component row (mitcad#4355) for selected placed components.
#include "MainWindow.hpp"

#include <array>
#include <utility>

#include <QAction>
#include <QCursor>
#include <QDebug>
#include <QMenu>
#include <QPoint>
#include <QScrollArea>
#include <QScrollBar>
#include <QStackedWidget>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QVector>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "framework/AutoselectPanel.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/GlassCard.hpp"
#include "framework/PlaceWatcher.hpp"
#include "framework/Ribbon.hpp"
#include "framework/SelectionCreate.hpp"
#include "framework/TestSync.hpp"
#include "print/MakeBodyCard.hpp"

namespace mitcad {

void MainWindow::updateSelectionCreate() {
  if (m_selectionCreate == nullptr) {
    return; // before the idle page is made
  }
  QVector<SelectionCreatePanel::Entry> entries;
  QStringList names;
  // None on the Make tab: the Make section is the card's there (mitcad#1178).
  const bool makeTab =
      m_ribbon != nullptr && Ribbon::workspaceOfTab(m_ribbon->currentTab()) == QLatin1String("MAKE");
  // In the Simulate workspace the shown tab's commands (mitcad#5947), titled
  // "Add to study": its study's conditions, not Design's Create commands.
  const QString studyKind = simulationTabKind();
  m_selectionCreate->setRowTitle(studyKind.isEmpty() ? tr("Create")
                                                     : tr("Add to study", "selection card: the Simulate tab's row"));
  if (m_mode == Mode::Idle && !m_selection.isEmpty() && !makeTab) {
    const Selection selection = m_selection;
    // Enabled as the ribbon shows it (updateActions, isAvailable): no query
    // here, which the model would refuse while a job computes.
    const auto fits = [this, &selection](const QString& id) {
      const CommandDef* def = m_registry->find(id);
      const QAction* action = def != nullptr ? m_registry->action(id) : nullptr;
      return action != nullptr && action->isEnabled() && takesWholeSelection(*def, selection);
    };
    const QStringList ids = studyKind.isEmpty() ? selectionCreateCommands(selection, fits)
                                                : simulationCreateCommands(selection, studyKind, fits);
    for (const QString& id : ids) {
      const CommandDef* def = m_registry->find(id);
      entries.append(SelectionCreatePanel::Entry{def->id, def->name, def->icon, def->tooltip});
      names << def->name;
    }
    // To-do (mitcad#8137), last: Add To-do's quick entry at the selected
    // thing. Not one of the logged Create commands, which make geometry.
    if (const QAction* todo = m_registry->action(QStringLiteral("comment.add"));
        todo != nullptr && todo->isEnabled() && quickTodoCommand()) {
      const CommandDef* def = m_registry->find(QStringLiteral("comment.add"));
      entries.append(SelectionCreatePanel::Entry{def->id, tr("To-do"), def->icon, def->tooltip});
    }
  }
  const bool changed = m_selectionCreate->setEntries(entries);
  const QString logged = selectionCreateLogText(names);
  // "Selection card create: Extrude | Revolve", in the Simulate workspace
  // "Selection card add to study: Fixed | Force" (mitcad#5947).
  const QString row = studyKind.isEmpty() ? QStringLiteral("create") : QStringLiteral("add to study");
  const QString seen = studyKind.isEmpty() ? logged : row + QStringLiteral(": ") + logged;
  if (seen != m_loggedSelectionCreate) {
    m_loggedSelectionCreate = seen;
    qDebug().noquote() << QStringLiteral("Selection card %1: %2").arg(row, logged);
  }
  // The Component row under it (mitcad#4355), on the same terms.
  const bool componentChanged = updateSelectionComponent(m_mode == Mode::Idle && !m_selection.isEmpty() && !makeTab);
  // The same buttons for another selection may stand elsewhere: the
  // selection's text above them is another (two components' lines after
  // one's, mitcad#4355), so their places are logged again.
  const bool rowsShown = !m_selectionCreate->entries().isEmpty() ||
                         (m_selectionComponent != nullptr && !m_selectionComponent->entries().isEmpty());
  const bool placesDue = changed || componentChanged || (rowsShown && m_selection != m_selectionCardPlacesOf);
  if (!placesDue) {
    return;
  }
  m_selectionCardPlacesOf = m_selection;
  logSelectionCardPlaces();
  if (!changed && !componentChanged) {
    return; // the rows as they were: only their places logged again
  }
  updateCommandCard();
#ifdef MITCAD_MACOS_NATIVE_UI
  refreshNativeInspector();
#endif
}

void MainWindow::logSelectionCardPlaces(bool buttonsOnly) {
  if (m_selectionCreate == nullptr) {
    return;
  }
  // Where each button is, for UI tests, once the card has laid it out;
  // what moves them later logs them again (watchSelectionCardButtons).
  // With buttonsOnly (the rows moved, not changed) only the buttons that
  // stand elsewhere than logged last, and nothing more.
  if (!buttonsOnly) {
    ++m_selectionCardPlacesDue;
  }
  TestSync::singleShot(300, m_selectionCreate, [this, buttonsOnly] {
    if (buttonsOnly) {
      // (A newer selection's places are logged all together, below.)
      if (m_selectionCardPlacesDue == 0) {
        logSelectionCardButtons();
      }
      return;
    }
    --m_selectionCardPlacesDue;
    if (!uiPlacesLogged()) {
      return;
    }
    m_loggedSelectionCardButtons.clear();
    logSelectionCardButtons();
    for (const auto& [row, panel] : selectionCardRows()) {
      // Whether every tile shows its label whole at the card's width
      // (mitcad#5574): "Selection card component labels: whole (3
      // columns)", else the cut ones.
      if (panel != nullptr && !panel->entries().isEmpty() && panel->isVisible()) {
        const QStringList cut = panel->cutLabels();
        qDebug().noquote() << QStringLiteral("Selection card %1 labels: %2 (%3 columns)")
                                  .arg(QLatin1String(row),
                                       cut.isEmpty() ? QStringLiteral("whole")
                                                     : QStringLiteral("cut ") + cut.join(QStringLiteral(", ")))
                                  .arg(panel->columns());
      }
    }
    logSelectionCardSections();
  });
}

std::array<std::pair<const char*, const SelectionCreatePanel*>, 2> MainWindow::selectionCardRows() const {
  return {{{"create", m_selectionCreate}, {"component", m_selectionComponent}}};
}

void MainWindow::watchSelectionCardButtons() {
  for (SelectionCreatePanel* row : {m_selectionCreate, m_selectionComponent}) {
    new PlaceWatcher(row, [this] {
      // A new selection's places are logged all together once its 300 ms
      // are over (updateSelectionCreate).
      if (m_selectionCardPlacesDue == 0) {
        logSelectionCardButtons();
      }
    });
  }
}

void MainWindow::logSelectionCardButtons() {
  if (!uiPlacesLogged()) {
    return;
  }
  for (const auto& [row, panel] : selectionCardRows()) {
    if (panel == nullptr) {
      continue;
    }
    for (int i = 0; i < panel->entries().size(); ++i) {
      const QToolButton* button = panel->button(i);
      if (button == nullptr || !button->isVisible()) {
        continue;
      }
      const QString name = QStringLiteral("%1 %2").arg(QLatin1String(row), panel->entries().at(i).name);
      const QPoint at = GlassCard::mapToHost(button, button->rect().center());
      const auto logged = m_loggedSelectionCardButtons.constFind(name);
      if (logged != m_loggedSelectionCardButtons.constEnd() && logged.value() == at) {
        continue;
      }
      m_loggedSelectionCardButtons.insert(name, at);
      qDebug().noquote() << QStringLiteral("Selection card %1 at %2,%3").arg(name).arg(at.x()).arg(at.y());
    }
  }
}

void MainWindow::logSelectionCardSections() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_commandPages == nullptr || m_idlePage == nullptr || m_commandPages->currentWidget() != m_idlePage) {
    return;
  }
  // The card: the Floating layout's glass card, else (Docked) the panel's
  // pages; what of it shows the page: the scroll area's viewport.
  const QWidget* card = m_commandCard != nullptr && m_commandCard->isAncestorOf(m_commandPages)
                            ? static_cast<const QWidget*>(m_commandCard)
                            : static_cast<const QWidget*>(m_commandPages);
  const auto* scroll = qobject_cast<const QScrollArea*>(m_idlePage);
  const QWidget* visible = scroll != nullptr ? scroll->viewport() : m_idlePage;
  const bool scrolled = scroll != nullptr && scroll->verticalScrollBar()->isVisible();
  const auto left = [](const QWidget* widget) { return GlassCard::mapToHost(widget, QPoint(0, 0)).x(); };
  const auto right = [](const QWidget* widget) {
    return GlassCard::mapToHost(widget, QPoint(widget->width() - 1, 0)).x();
  };
  const std::pair<const char*, const QWidget*> sections[] = {
      {"Make", m_makeCard},
      {"Create", m_selectionCreate},
      {"Component", m_selectionComponent},
      {"Autoselect", m_autoselect}};
  for (const auto& [name, section] : sections) {
    if (section == nullptr || !section->isVisible()) {
      continue;
    }
    qDebug().noquote() << QStringLiteral("Selection card section %1: %2..%3 of card %4..%5, visible to %6%7")
                              .arg(QLatin1String(name))
                              .arg(left(section))
                              .arg(right(section))
                              .arg(left(card))
                              .arg(right(card))
                              .arg(right(visible))
                              .arg(scrolled ? QStringLiteral(", scrolled") : QString());
  }
}

// ---------------------------------------------------------------------------
// The Component row (mitcad#4355, GitHub mitcad/Mitcad#1419): the commands
// of the selected components' context menus, each for the whole selection.

bool MainWindow::updateSelectionComponent(bool shown) {
  if (m_selectionComponent == nullptr) {
    return false;
  }
  QVector<SelectionCreatePanel::Entry> entries;
  const Selection selection = m_selection;
  if (shown && m_controller != nullptr) {
    const bool readOnly = windowReadOnly();
    for (const QString& id : selectionComponentCommands(selection, m_controller->allGrounded(selection))) {
      SelectionCreatePanel::Entry entry;
      entry.id = id;
      if (id == QLatin1String(kComponentCopy)) {
        entry.name = tr("Copy");
        entry.icon = QStringLiteral("copy");
        entry.tooltip = tr("Copies the selected components for a Paste in this design or another open one");
      } else if (readOnly) {
        continue; // Copy alone in a window that changes nothing
      } else if (id == QLatin1String(kComponentMoveCopy)) {
        // Enabled as the ribbon shows it, for this selection as its
        // context menu offers it.
        const CommandDef* def = m_registry->find(id);
        const QAction* action = def != nullptr ? m_registry->action(id) : nullptr;
        if (action == nullptr || !action->isEnabled() || (def->offeredAtTop && !def->offeredAtTop(selection))) {
          continue;
        }
        entry.name = def->name;
        entry.icon = def->icon;
        entry.tooltip = def->tooltip;
      } else if (id == QLatin1String(kComponentMaterial)) {
        entry.name = tr("Material");
        entry.icon = QStringLiteral("material");
        entry.tooltip = tr("Assigns a material to the selected components' bodies");
      } else if (id == QLatin1String(kComponentGround)) {
        entry.name = tr("Ground", "assembly: fix an occurrence in place");
        entry.icon = QStringLiteral("ground");
        entry.tooltip = tr("Fixes the selected components in place");
      } else if (id == QLatin1String(kComponentUnground)) {
        entry.name = tr("Unground");
        entry.icon = QStringLiteral("ground");
        entry.tooltip = tr("Lets the selected components move again");
      } else if (id == QLatin1String(kComponentSelectable)) {
        entry.name = tr("Selectable");
        entry.icon = QStringLiteral("select");
        entry.tooltip = tr("Whether the view picks the selected components; off, it passes them by");
        entry.checked = m_controller->allSelectable(selection) ? 1 : 0;
      }
      entries.append(entry);
    }
  }
  const bool changed = m_selectionComponent->setEntries(entries);
  QStringList names;
  for (const SelectionCreatePanel::Entry& entry : std::as_const(entries)) {
    names << (entry.checked == 1 ? entry.name + QStringLiteral(" (checked)") : entry.name);
  }
  const QString logged = selectionCreateLogText(names);
  if (logged != m_loggedSelectionComponent) {
    m_loggedSelectionComponent = logged;
    qDebug().noquote() << QStringLiteral("Selection card component: %1").arg(logged);
  }
  return changed;
}

void MainWindow::selectionComponentChosen(const QString& id) {
  if (m_mode != Mode::Idle || m_controller == nullptr || modelBusy()) {
    return;
  }
  const Selection selection = m_selection;
  if (selectionCreateKind(selection) != SelectionCreateKind::Components) {
    return;
  }
  const QVector<SelectionCreatePanel::Entry>& entries = m_selectionComponent->entries();
  int index = -1;
  for (int i = 0; i < entries.size(); ++i) {
    if (entries.at(i).id == id) {
      index = i;
    }
  }
  qDebug().noquote() << QStringLiteral("Selection card component chose %1 for %2 components")
                            .arg(index >= 0 ? entries.at(index).name : id)
                            .arg(static_cast<int>(selection.size()));
  if (id == QLatin1String(kComponentCopy)) {
    m_controller->copyItems(selection);
  } else if (id == QLatin1String(kComponentMoveCopy)) {
    // As the ribbon starts it: the selection goes to its inputs.
    trigger(id);
  } else if (id == QLatin1String(kComponentMaterial)) {
    // Material ▸ of the selected components under its button, as their
    // rows' (filled as it opens).
    QToolButton* button = m_selectionComponent->button(index);
    QMenu* menu = m_controller->componentMaterialMenu(this, selection);
    connect(menu, &QMenu::aboutToHide, menu, &QObject::deleteLater);
    const QPoint at = button != nullptr ? button->mapToGlobal(QPoint(0, button->height())) : QCursor::pos();
    menu->popup(at);
  } else if (id == QLatin1String(kComponentGround) || id == QLatin1String(kComponentUnground)) {
    m_controller->groundOccurrences(selection, id == QLatin1String(kComponentGround));
  } else if (id == QLatin1String(kComponentSelectable)) {
    m_controller->setSelectable(selection, !m_controller->allSelectable(selection));
  }
}

} // namespace mitcad
