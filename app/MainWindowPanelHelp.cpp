// SPDX-License-Identifier: MIT
// A command panel's Help button (mitcad#4943, GitHub mitcad/Mitcad#1648):
// the last button of the panel's title row, in the Docked and the Floating
// layout alike, opens the User Guide in the web browser at the command's
// section (commands/GuideSections.cpp: the guide's heading for the
// command's id, its anchor in the English guide's chapter file that has it,
// mitcad#5699), or at the
// guide's start in the interface language, as Help › User Guide does, for
// a command the guide has no section of its own for. A click logs
// "Panel <command> help opened: <address>"; the button's place is logged
// as "Panel <command> help at x,y" (CommandPanel::addHeaderAction). Before
// it, for a command with settings in Preferences, the card's settings
// button (mitcad#5827, addSettingsButton). The Selection card makes the
// same button itself for its own page (mitcad#6009,
// createSelectionCardSettingsButton).
#include "MainWindow.hpp"

#include <algorithm>
#include <memory>
#include <utility>
#include <vector>

#include <QAction>
#include <QEvent>
#include <QGridLayout>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QLabel>
#include <QObject>
#include <QPointer>
#include <QSizePolicy>
#include <QString>
#include <QStringList>
#include <QStyleHints>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "commands/GuideSections.hpp"
#include "framework/Command.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/GlassCard.hpp"
#include "framework/Icons.hpp"
#include "framework/Language.hpp"
#include "framework/PanelTabRail.hpp"
#include "framework/PlaceWatcher.hpp"
#include "framework/PreferenceLinks.hpp"
#include "framework/TestSync.hpp"
#include "framework/UiSizes.hpp"
#include "framework/UserGuide.hpp"
#include "report/ReportCenter.hpp"

namespace mitcad {
namespace {

// The panel's Help action, owned by `owner` (the panel): its tooltip names
// what it opens, the section's heading where the guide has one.
QAction* guideAction(QObject* owner, const CommandDef& def) {
  const QString heading = guideSection(def.id);
  auto* help = new QAction(themeIcon(QStringLiteral("help-mark")), MainWindow::tr("Help"), owner);
  // "command_panel.help": its button is "commandHeader_help", logged as
  // "Panel <command> help at x,y".
  help->setObjectName(QStringLiteral("command_panel.help"));
  help->setToolTip(heading.isEmpty()
                       ? MainWindow::tr("Opens the User Guide in the web browser")
                       : MainWindow::tr("Opens the User Guide at %1 in the web browser").arg(heading));
  QObject::connect(help, &QAction::triggered, owner, [heading, name = def.name] {
    const QStringList translated =
        QStringLiteral(MITCAD_GUIDE_LANGUAGES).split(QLatin1Char(','), Qt::SkipEmptyParts);
    const QString url = guideSectionUrl(QStringLiteral(MITCAD_GUIDE_URL), translated, interfaceLanguage(), heading,
                                        guideChapter(heading));
    qDebug().noquote() << QStringLiteral("Panel %1 help opened: %2").arg(name, url);
    openExternalUrl(QUrl(url));
  });
  return help;
}

// Tab between the 3D view and the Selection card's settings button
// (mitcad#6453): the button comes right after the view's own stops, the
// orientation cube's Home button and its handle (mitcad#3453), and Shift+Tab
// goes back to them. Qt's Tab order gives that in one window
// (syncSelectionCardSettingsButton), but it ends at the window's edge, where
// the card may be a window of its own (the macOS glass, a torn-off dock),
// and passes buttons by where the system keeps Tab to the text fields and
// lists (macOS without keyboard navigation): so the step is made here. While
// the button is hidden the keys are left alone.
class SelectionCardTab : public QObject {
public:
  SelectionCardTab(PreferenceLinkButton* button, OcctViewer* viewer)
      : QObject(button), m_button(button), m_viewer(viewer) {
    button->installEventFilter(this);
    viewer->installEventFilter(this);
    if (QWidget* handle = viewer->cubeHandle()) {
      handle->installEventFilter(this);
    }
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::KeyPress && step(watched, *static_cast<const QKeyEvent*>(event))) {
      return true;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  bool step(const QObject* watched, const QKeyEvent& key) {
    const Qt::KeyboardModifiers held =
        key.modifiers() & ~Qt::KeyboardModifiers(Qt::ShiftModifier | Qt::KeypadModifier);
    if ((key.key() != Qt::Key_Tab && key.key() != Qt::Key_Backtab) || held != Qt::NoModifier ||
        m_viewer.isNull() || !m_button->isVisible() || !m_button->isEnabled()) {
      return false;
    }
    const bool back = key.key() == Qt::Key_Backtab || key.modifiers().testFlag(Qt::ShiftModifier);
    QWidget* home = m_viewer->homeButton();
    const bool homeStop = home != nullptr && home->isVisible() &&
                          QGuiApplication::styleHints()->tabFocusBehavior() == Qt::TabFocusAllControls;
    if (watched == m_button) {
      if (!back || !m_viewer->isVisible()) {
        return false; // on in the window's own order
      }
      QWidget* window = m_viewer->window();
      if (m_button->window() != window) {
        window->activateWindow();
        TestInputTime::activated(window);
      }
      (homeStop ? home : static_cast<QWidget*>(m_viewer.data()))->setFocus(Qt::BacktabFocusReason);
      return true;
    }
    // From the view itself only where its Home button is no stop.
    if (back || (watched == m_viewer.data() && homeStop)) {
      return false;
    }
    m_button->giveKeyboard(Qt::TabFocusReason);
    return true;
  }

  PreferenceLinkButton* m_button; // the parent
  QPointer<OcctViewer> m_viewer;
};

// Tab from the 3D view to the rows of an inspection's answer that have
// commands (mitcad#7579: Interference's pairs): right after the view's own
// stops, as the Selection card's button above, and for the same reasons.
// The panel's own Tab goes on from there. Without such rows the key is left
// alone.
class ResultRowsTab : public QObject {
public:
  ResultRowsTab(CommandPanel* panel, OcctViewer* viewer) : QObject(panel), m_panel(panel), m_viewer(viewer) {
    viewer->installEventFilter(this);
    if (QWidget* handle = viewer->cubeHandle()) {
      handle->installEventFilter(this);
    }
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::KeyPress && !m_viewer.isNull()) {
      const auto* key = static_cast<const QKeyEvent*>(event);
      const QWidget* home = m_viewer->homeButton();
      const bool homeNext = watched == m_viewer.data() && home != nullptr && home->isVisible() &&
                            QGuiApplication::styleHints()->tabFocusBehavior() == Qt::TabFocusAllControls;
      if (key->key() == Qt::Key_Tab && (key->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier && !homeNext &&
          m_panel->focusResultRows()) {
        return true;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  CommandPanel* m_panel; // the parent
  QPointer<OcctViewer> m_viewer;
};

} // namespace

void MainWindow::addResultRowsTab(CommandPanel& panel) { new ResultRowsTab(&panel, m_viewer); }

// (The paused AppKit frontend's command form, MITCAD_MACOS_NATIVE_UI, has
// no Help button yet: macOS shows the shared Qt panel.)
void MainWindow::addGuideButton(CommandPanel& panel, const CommandDef& def) {
  panel.addHeaderAction(guideAction(&panel, def));
}

// A card's settings button (mitcad#5827): the title row's button before
// Help for a command with settings in Preferences (settingsLinkOf), for a
// new feature and an edit, Docked and Floating alike: flat, icon-only, its
// tooltip and accessible name naming the settings it opens. It is the last
// stop of the card's Tab, after the fields (addHeaderStop, mitcad#6317); a
// click leaves the keyboard in the field. A click, Space, Return or Enter
// opens Preferences on the page holding them, the setting shown
// (PreferenceLinks::open, "Preference link <id> opened"); the card and its
// values stay. Logged as "Panel <command> settings button: <id>" when made
// and "Panel <command> settings at x,y". Project on a drawing sketch has
// none: it does not show its box for the next sketch on a face
// (mitcad#6815).
void MainWindow::addSettingsButton(CommandPanel& panel, const CommandDef& def) {
  const QString id = settingsLinkOf(def, m_session ? &m_session->state() : nullptr);
  PreferenceLinkButton* button = PreferenceLinkButton::create(id, &panel);
  if (button == nullptr) {
    return; // no settings in Preferences
  }
  // Named "commandHeader_settings".
  panel.addHeaderStop(button, QStringLiteral("settings"));
  qDebug().noquote() << QStringLiteral("Panel %1 settings button: %2").arg(def.name, id);
}

void MainWindow::addTabsButton(CommandPanel& panel) {
  if (!panel.hasTabs()) {
    return;
  }
  // Named "commandHeader_tabs"; Tab reaches it after the fields.
  panel.addHeaderStop(new PanelTabsButton(panel), QStringLiteral("tabs"));
}

void MainWindow::addPanelTabs(CommandPanel& panel, QWidget& page) {
  if (!panel.hasTabs()) {
    return;
  }
  page.layout()->addWidget(new PanelTabStrip(panel));
  // The keyboard leaves the fields before they are hidden, so that a value
  // being typed is taken first.
  auto* rail = new PanelTabRail(panel, page, [this] { m_viewer->setFocus(); });
  rail->moved = [view = QPointer<OcctViewer>(m_viewer)](const QRect& global) {
    if (view) {
      view->setTabsRect(global.isEmpty() ? QRect() : QRect(view->mapFromGlobal(global.topLeft()), global.size()));
    }
  };
  if (m_floating == nullptr) {
    // Docked, the orientation cube stands in the view's corner: beside the
    // tabs, not under them. (Floating, it stands above the card.)
    // The window closed with the panel open, the view goes first.
    rail->viewCovered = [view = QPointer<OcctViewer>(m_viewer)](int width) {
      if (view) {
        view->setOverlayInsets(QMargins(0, 0, width, 0));
      }
    };
  }
}

// The Selection card's settings button (mitcad#6009): the card is no
// command card (no CommandPanel title row), so it makes the button itself,
// the same button as a command card's (PreferenceLinkButton: the `settings`
// icon, flat, icon-only), in the card's own button size as the arrows of
// Select Parent and Select Child beside it: at the right end of the card's
// heading row, after the arrows. Tab reaches it from the 3D view
// (SelectionCardTab, mitcad#6453), Space, Return and Enter press it, and a
// click leaves the keyboard where it was. Shown while the card shows the
// selection's lines, Docked and Floating alike. Its tooltip and accessible
// name say which settings it opens (kSelectionCardSettingsLink:
// Preferences › Selection card); a click opens Preferences on that page,
// the lines' control shown (PreferenceLinks::open, "Preference link
// selection_card_settings opened"). Logged as "Selection card settings at
// x,y" where it is and "Selection card title row: <buttons>" for the
// buttons on the heading's row, left to right.
void MainWindow::createSelectionCardSettingsButton(QGridLayout* place) {
  const PreferenceLink* link = PreferenceLinks::find(QLatin1String(kSelectionCardSettingsLink));
  if (link == nullptr || place == nullptr) {
    return;
  }
  m_selectionCardSettingsColumn = new QWidget;
  m_selectionCardSettingsColumn->setObjectName(QStringLiteral("selectionCardSettingsColumn"));
  auto* column = new QVBoxLayout(m_selectionCardSettingsColumn);
  // As the arrows' column: its button on the heading's row.
  column->setContentsMargins(0, 2, 0, 0);
  column->setSpacing(0);
  m_selectionCardSettings = new PreferenceLinkButton(*link, m_selectionCardSettingsColumn);
  m_selectionCardSettings->setObjectName(QStringLiteral("selectionCardSettings"));
  setFlatCardButton(m_selectionCardSettings);
  m_selectionCardSettings->setIconSize(uiIconSize(16, 16));
  m_selectionCardSettings->setFixedSize(uiRoomSize(24), uiRoomSize(24));
  new SelectionCardTab(m_selectionCardSettings, m_viewer);
  column->addWidget(m_selectionCardSettings);
  column->addStretch(1);
  // No room kept while hidden: a card with nothing selected is as before.
  QSizePolicy policy = m_selectionCardSettingsColumn->sizePolicy();
  policy.setRetainSizeWhenHidden(false);
  m_selectionCardSettingsColumn->setSizePolicy(policy);
  m_selectionCardSettingsColumn->hide();
  place->addWidget(m_selectionCardSettingsColumn, 0, 2, Qt::AlignTop | Qt::AlignRight);
  // Where it is and what is on its row, once laid out (UI tests).
  new PlaceWatcher(m_selectionCardSettings, [this] { logSelectionCardTitleRow(); });
}

void MainWindow::syncSelectionCardSettingsButton(bool shown) {
  if (m_selectionCardSettingsColumn == nullptr) {
    return;
  }
  if (m_selectionCardSettingsColumn->isHidden() == shown) {
    // Hidden with the keyboard on it (Esc clears the selection): the
    // keyboard goes back to the view, not to the next widget in the window.
    if (!shown && m_selectionCardSettings->hasFocus() && m_viewer->isVisible()) {
      if (m_selectionCardSettings->window() != m_viewer->window()) {
        m_viewer->window()->activateWindow();
        TestInputTime::activated(m_viewer->window());
      }
      m_viewer->setFocus(Qt::OtherFocusReason);
    }
    m_selectionCardSettingsColumn->setVisible(shown);
    // Tab's place after the view's stops (mitcad#6453), again each time: a
    // dock torn off and put back goes to the end of the window's order. No
    // widget gets the keyboard by it.
    if (QWidget* handle = m_viewer->cubeHandle();
        shown && handle != nullptr && handle->window() == m_selectionCardSettings->window()) {
      QWidget::setTabOrder(handle, m_selectionCardSettings);
    }
  }
  if (!shown) {
    // Shown again, its place and row are logged again (PlaceWatcher).
    m_selectionCardSettingsOf = Selection();
    m_loggedSelectionCardSettings.clear();
    m_loggedSelectionCardTitleRow.clear();
    return;
  }
  if (m_selection == m_selectionCardSettingsOf) {
    return;
  }
  // Another selection's card: its place and row logged again once the
  // card has laid it out, as the Create row's buttons are.
  m_selectionCardSettingsOf = m_selection;
  m_loggedSelectionCardSettings.clear();
  m_loggedSelectionCardTitleRow.clear();
  TestSync::singleShot(300, m_selectionCardSettings, [this] { logSelectionCardTitleRow(); });
}

void MainWindow::logSelectionCardTitleRow() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_idleInfo == nullptr || !m_idleInfo->isVisible() || m_selectionCardSettings == nullptr ||
      !m_selectionCardSettings->isVisible()) {
    return;
  }
  const QPoint at = GlassCard::mapToHost(m_selectionCardSettings, m_selectionCardSettings->rect().center());
  const QString place = QStringLiteral("Selection card settings at %1,%2").arg(at.x()).arg(at.y());
  if (place != m_loggedSelectionCardSettings) {
    m_loggedSelectionCardSettings = place;
    qDebug().noquote() << place;
  }
  // The heading's row: the card text's first line.
  const int lineTop = GlassCard::mapToHost(m_idleInfo, QPoint(0, m_idleInfo->contentsRect().top())).y();
  const int lineBottom = lineTop + m_idleInfo->fontMetrics().height();
  struct Named {
    const QWidget* button;
    const char* name;
  };
  const Named buttons[] = {{m_selectParentButton, "select parent"},
                           {m_selectChildButton, "select child"},
                           {m_selectionCardSettings, "settings"}};
  std::vector<std::pair<int, QString>> onRow;
  for (const Named& each : buttons) {
    if (each.button == nullptr || !each.button->isVisible()) {
      continue;
    }
    const QPoint top = GlassCard::mapToHost(each.button, QPoint(0, 0));
    if (top.y() < lineBottom && top.y() + each.button->height() > lineTop) {
      onRow.emplace_back(top.x(), QLatin1String(each.name));
    }
  }
  std::sort(onRow.begin(), onRow.end());
  QStringList names;
  for (const auto& each : onRow) {
    names << each.second;
  }
  const QString line = QStringLiteral("Selection card title row: %1").arg(names.join(QStringLiteral(", ")));
  if (line != m_loggedSelectionCardTitleRow) {
    m_loggedSelectionCardTitleRow = line;
    qDebug().noquote() << line;
  }
}

} // namespace mitcad
