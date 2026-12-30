// SPDX-License-Identifier: MIT
// The tabs of a command's panel (CommandDef::tabs): the inputs of one tab
// shown at a time. The rail that shows the tabs is PanelTabRail.
#include "CommandPanel.hpp"

#include <algorithm>

#include <QDebug>
#include <QFormLayout>
#include <QLabel>
#include <QSettings>
#include <QSignalBlocker>
#include <QToolButton>

#include "Command.hpp"
#include "NoteRow.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

QString tabsOnKey() { return QStringLiteral("panelTabs/on"); }

} // namespace

QString CommandPanel::tabOf(const Row& row) const {
  const Row* own = row.list.isEmpty() ? &row : m_byKey.value(row.list);
  return own != nullptr && own->input != nullptr ? own->input->tab : QString();
}

bool CommandPanel::inOtherTab(const Row& row) const {
  if (!tabbed()) {
    return false;
  }
  const QString tab = tabOf(row);
  return !tab.isEmpty() && tab != m_tab;
}

bool CommandPanel::headingShown(const Row& head, bool any) const {
  if (!any || inOtherTab(head)) {
    return false;
  }
  return !tabbed() || std::none_of(m_def.tabs.begin(), m_def.tabs.end(), [&](const PanelTab& tab) {
    return tab.id == m_tab && tab.label == head.input->heading;
  });
}

void CommandPanel::styleHeadings() {
  const bool fixed = tabbed();
  for (const auto& row : m_rows) {
    if (row->headingButton == nullptr) {
      continue;
    }
    {
      // No button to fold by, for a screen reader neither.
      const QSignalBlocker blocker(row->headingButton);
      row->headingButton->setCheckable(!fixed);
      if (!fixed) {
        row->headingButton->setChecked(!row->folded);
      }
    }
    row->headingButton->setAttribute(Qt::WA_TransparentForMouseEvents, fixed);
    row->headingButton->setFocusPolicy(fixed ? Qt::NoFocus : Qt::TabFocus);
    row->headingButton->setArrowType(fixed ? Qt::NoArrow : row->folded ? Qt::RightArrow : Qt::DownArrow);
    row->headingButton->setToolButtonStyle(fixed ? Qt::ToolButtonTextOnly : Qt::ToolButtonTextBesideIcon);
    updateHeadingSummary(*row);
  }
  if (m_tabTitle != nullptr) {
    m_form->setRowVisible(m_tabTitle, fixed);
  }
}

void CommandPanel::startTabs() {
  if (m_def.tabs.isEmpty()) {
    return;
  }
  const QSettings settings;
  m_tabsOn = settings.value(tabsOnKey(), true).toBool();
  m_tab = m_def.tabs.front().id;
  if (m_editing && !m_def.tabsRemember.isEmpty()) {
    const QString kept = settings.value(QStringLiteral("panelTabs/") + m_def.tabsRemember).toString();
    if (std::any_of(m_def.tabs.begin(), m_def.tabs.end(), [&](const PanelTab& tab) { return tab.id == kept; })) {
      m_tab = kept;
    }
  }
}

QVector<PanelTab> CommandPanel::shownTabs() const {
  QVector<PanelTab> shown;
  if (!tabbed()) {
    return shown;
  }
  for (const PanelTab& tab : m_def.tabs) {
    if (std::any_of(m_rows.begin(), m_rows.end(),
                    [&](const std::unique_ptr<Row>& row) { return row->shownNow && tabOf(*row) == tab.id; })) {
      shown.push_back(tab);
    }
  }
  return shown;
}

bool CommandPanel::keepTabShown() {
  if (!tabbed()) {
    return false;
  }
  const QVector<PanelTab> shown = shownTabs();
  const auto current = std::find_if(shown.begin(), shown.end(), [this](const PanelTab& tab) { return tab.id == m_tab; });
  const bool moved = current == shown.end() && !shown.isEmpty();
  if (moved) {
    m_tab = shown.front().id;
  }
  if (m_tabTitle != nullptr) {
    m_tabTitle->setText(moved ? shown.front().label : current != shown.end() ? current->label : QString());
    m_tabTitle->setStyleSheet(QStringLiteral("QLabel { color: %1; font-weight: 600; background: transparent; }")
                                  .arg(accentColor(palette()).name()));
  }
  emit tabsChanged();
  return moved;
}

bool CommandPanel::tabHasError(const QString& id) const {
  return std::any_of(m_rows.begin(), m_rows.end(), [&](const std::unique_ptr<Row>& row) {
    return row->shownNow && tabOf(*row) == id &&
           (!m_notes.value(row->key).first.isEmpty() || (row->noteRow != nullptr && row->noteRow->saysError()));
  });
}

int CommandPanel::steadyHeight(int height, int width) {
  if (!tabbed()) {
    m_tallestTab = 0;
    return height;
  }
  if (m_tallestTab == 0) {
    // Not shown yet, the other tabs' heights are reckoned from their rows:
    // near enough that the card keeps one height, and a tab that does need
    // more still gets it when it is shown.
    const int now = tabRowsHeight(m_tab, width);
    for (const PanelTab& tab : shownTabs()) {
      m_tallestTab = std::max(m_tallestTab, height - now + tabRowsHeight(tab.id, width));
    }
  }
  m_tallestTab = std::max(m_tallestTab, height);
  return m_tallestTab;
}

int CommandPanel::tabRowsHeight(const QString& id, int width) const {
  if (m_form == nullptr) {
    return 0;
  }
  const int across = std::max(0, m_form->horizontalSpacing());
  const int down = std::max(0, m_form->verticalSpacing());
  int all = 0;
  for (const std::unique_ptr<Row>& row : m_rows) {
    if (!row->shownNow || row->form != m_form || row->field == nullptr || tabOf(*row) != id) {
      continue;
    }
    if (row->heading != nullptr) {
      all += row->heading->sizeHint().height() + down;
    }
    if (row->title != nullptr) {
      all += row->title->sizeHint().height() + down;
    }
    const QSize field = row->field->sizeHint();
    const int label = row->label != nullptr ? row->label->sizeHint().height() : 0;
    // A label its field does not fit beside stands above it.
    const bool above =
        label > 0 && row->label->sizeHint().width() + across + row->field->minimumSizeHint().width() > width;
    const int high = row->field->hasHeightForWidth() ? row->field->heightForWidth(width) : field.height();
    all += (above ? label + down + high : std::max(label, high)) + down;
  }
  return all;
}

const CommandPanel::Row* CommandPanel::keyboardRow() const {
  const QWidget* had = window()->focusWidget();
  if (had == nullptr || !isAncestorOf(had)) {
    return nullptr;
  }
  const auto found = std::find_if(m_rows.begin(), m_rows.end(), [had](const std::unique_ptr<Row>& row) {
    return row->input != nullptr && row->field != nullptr && (row->field == had || row->field->isAncestorOf(had));
  });
  return found != m_rows.end() ? found->get() : nullptr;
}

void CommandPanel::setTab(const QString& id, bool byUser) {
  if (byUser && !m_def.tabsRemember.isEmpty()) {
    QSettings().setValue(QStringLiteral("panelTabs/") + m_def.tabsRemember, id);
  }
  if (!tabbed() || id == m_tab) {
    return;
  }
  m_tab = id;
  // A field on the tab before lets the keyboard go before it is hidden, its
  // value taken: Qt would hand it to a field nobody chose.
  if (const Row* row = keyboardRow(); row != nullptr && inOtherTab(*row)) {
    window()->focusWidget()->clearFocus();
  }
  qDebug().noquote() << QStringLiteral("Panel %1 tab %2").arg(m_def.name, id);
  if (m_lastState) {
    const CommandState state = *m_lastState; // refresh keeps a copy of its own
    refresh(state);
  }
  scheduleLogLayout();
}

void CommandPanel::setTabsOn(bool on) {
  if (!hasTabs() || on == m_tabsOn) {
    return;
  }
  QSettings().setValue(tabsOnKey(), on);
  m_tabsOn = on;
  // The field being edited stays in sight, with the keyboard: on its tab,
  // or in its section, open.
  if (const Row* row = keyboardRow(); row != nullptr && !tabOf(*row).isEmpty()) {
    if (on) {
      m_tab = tabOf(*row);
    } else if (inFoldedSection(*row)) {
      setSectionOpen(row->section, true);
    }
  }
  qDebug().noquote() << QStringLiteral("Panel %1 tabs %2").arg(m_def.name, on ? QStringLiteral("on") : QStringLiteral("off"));
  styleHeadings();
  if (m_lastState) {
    const CommandState state = *m_lastState;
    refresh(state);
  }
  // The message's lines a folded section's line says, left out or not.
  const QString given = m_givenMessage;
  setMessage(given, m_givenLevel);
  emit tabsChanged();
  scheduleLogLayout();
}

void CommandPanel::showTabOf(const QString& key) {
  const Row* row = m_byKey.value(key);
  if (row == nullptr || !inOtherTab(*row)) {
    return;
  }
  // A tab without any input now is not there to show: it would fall back to
  // the first one.
  const QString id = tabOf(*row);
  const QVector<PanelTab> shown = shownTabs();
  if (std::any_of(shown.begin(), shown.end(), [&id](const PanelTab& tab) { return tab.id == id; })) {
    setTab(id);
  }
}

void CommandPanel::setTabStrip(const QStringList& values) {
  if (values == m_tabStrip) {
    return;
  }
  m_tabStrip = values;
  qDebug().noquote() << QStringLiteral("Panel %1 strip: %2").arg(m_def.name, values.join(QStringLiteral(" | ")));
  emit tabsChanged();
}

} // namespace mitcad
