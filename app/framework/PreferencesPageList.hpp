// SPDX-License-Identifier: MIT
#pragma once

// The page list of the Preferences dialog and of the Settings window's page
// list (mitcad#5812): the pages under the headings of their groups (Look,
// Work, Files, Input, Connect). A heading is a row of its own that cannot be
// chosen; a page's row carries the page's index (from 0, in the order the
// pages were added), so that the list's rows and the pages' indexes are
// told apart everywhere: the search's counts, the page shown, Restore
// Defaults' page. The list's delegate (mitcad#6407) draws the headings in
// the secondary text's color and the selected page's icon in the
// selection's text color, both read as the row is painted, so that they
// follow the theme.

#include <QColor>
#include <QEvent>
#include <QFont>
#include <QIcon>
#include <QKeyEvent>
#include <QListWidget>
#include <QListWidgetItem>
#include <QModelIndex>
#include <QObject>
#include <QPalette>
#include <QPixmap>
#include <QString>
#include <QStyle>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QVariant>
#include <QWidget>
#include <Qt>

#include "Icons.hpp"
#include "Theme.hpp"

namespace mitcad {

// The item data role that holds a page row's page index; a heading has none.
inline constexpr int kPreferencesPageIndexRole = Qt::UserRole + 1;
// The item data role that is true on a heading.
inline constexpr int kPreferencesHeadingRole = Qt::UserRole + 2;

// Home and End in a list with headings: the list's own keys go to its first
// or last row, and a heading there cannot be chosen, so the current page
// would stay; these go to the first or last page's row instead.
class PreferencesPageListKeys final : public QObject {
public:
  using QObject::QObject;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    auto* list = qobject_cast<QListWidget*>(watched);
    if (list == nullptr || event->type() != QEvent::KeyPress) {
      return QObject::eventFilter(watched, event);
    }
    const auto* key = static_cast<QKeyEvent*>(event);
    Qt::KeyboardModifiers modifiers = key->modifiers();
    modifiers.setFlag(Qt::KeypadModifier, false);
    if ((key->key() != Qt::Key_Home && key->key() != Qt::Key_End) ||
        (modifiers != Qt::NoModifier && modifiers != Qt::ControlModifier)) {
      return QObject::eventFilter(watched, event);
    }
    const bool home = key->key() == Qt::Key_Home;
    const int count = list->count();
    for (int step = 0; step < count; ++step) {
      const int row = home ? step : count - 1 - step;
      const QListWidgetItem* item = list->item(row);
      if (item != nullptr && !item->isHidden() && item->flags().testFlag(Qt::ItemIsEnabled)) {
        list->setCurrentRow(row);
        list->scrollToItem(item);
        return true;
      }
    }
    return true;
  }
};

// The ink of the selected row on `palette`'s selection color in `group`:
// the selected text's color; where that has less than 3:1 on it (a
// platform's palette may keep it white on a light selection), the one of the
// text and the window color that stands out most.
inline QColor preferencesSelectedInk(const QPalette& palette, QPalette::ColorGroup group) {
  const QColor fill = palette.color(group, QPalette::Highlight);
  QColor ink = palette.color(group, QPalette::HighlightedText);
  if (contrastRatio(ink, fill) >= 3.0) {
    return ink;
  }
  for (const QPalette::ColorRole role : {QPalette::Text, QPalette::Window}) {
    const QColor other = palette.color(QPalette::Active, role);
    if (contrastRatio(other, fill) > contrastRatio(ink, fill)) {
      ink = other;
    }
  }
  return ink;
}

// Draws the list's rows (mitcad#6407): a heading in TextSecondary, at least
// 4.5:1 on the list (the platform's placeholder color, used before, had
// about 4:1 on a light one); the selected page's icon in the selected
// text's color (selectedIconPixmap), as its own colors nearly vanish on the
// selection's blue.
class PreferencesPageListDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    if (index.data(kPreferencesHeadingRole).toBool()) {
      // Every group: the row is not enabled, and is not greyed for it.
      option->palette.setColor(QPalette::Text, themeColor(ColorRole::TextSecondary, option->palette));
      return;
    }
    if (!option->state.testFlag(QStyle::State_Selected)) {
      return;
    }
    const QPalette::ColorGroup group = !option->state.testFlag(QStyle::State_Enabled) ? QPalette::Disabled
                                       : option->state.testFlag(QStyle::State_Active) ? QPalette::Active
                                                                                      : QPalette::Inactive;
    const QColor ink = preferencesSelectedInk(option->palette, group);
    option->palette.setColor(group, QPalette::HighlightedText, ink);
    if (option->icon.isNull()) {
      return;
    }
    const qreal ratio = option->widget != nullptr ? option->widget->devicePixelRatioF() : 1.0;
    const QPixmap mark = selectedIconPixmap(option->icon, option->decorationSize, ratio, ink);
    // Both modes, so that no style tints it again.
    QIcon selected;
    selected.addPixmap(mark, QIcon::Normal);
    selected.addPixmap(mark, QIcon::Selected);
    option->icon = selected;
  }
};

// The list's keys and row painting, given with its first row.
inline void preparePreferencesPageList(QListWidget* list) {
  if (list->property("preferencesPageListPrepared").toBool()) {
    return;
  }
  list->setProperty("preferencesPageListPrepared", true);
  list->installEventFilter(new PreferencesPageListKeys(list));
  list->setItemDelegate(new PreferencesPageListDelegate(list));
}

// Adds a group's heading: not selectable nor focusable, in the secondary
// text's color (not greyed as a disabled row would be; the delegate's),
// smaller and bold.
inline QListWidgetItem* addPreferencesHeading(QListWidget* list, const QString& title) {
  preparePreferencesPageList(list);
  auto* item = new QListWidgetItem(title, list);
  item->setFlags(Qt::NoItemFlags);
  QFont font = list->font();
  font.setBold(true);
  font.setPointSizeF(font.pointSizeF() > 0 ? font.pointSizeF() * 0.9 : font.pointSizeF());
  item->setFont(font);
  item->setData(kPreferencesHeadingRole, true); // also read by UI tests
  return item;
}

// Adds a page's row with its icon; `page` is its index.
inline QListWidgetItem* addPreferencesPageRow(QListWidget* list, const QString& name, const QIcon& icon, int page) {
  preparePreferencesPageList(list);
  auto* item = new QListWidgetItem(icon, name, list);
  item->setData(kPreferencesPageIndexRole, page);
  return item;
}

// Whether a row of the list is a group's heading.
inline bool preferencesRowIsHeading(const QListWidget* list, int row) {
  const QListWidgetItem* item = list != nullptr ? list->item(row) : nullptr;
  return item != nullptr && !item->data(kPreferencesPageIndexRole).isValid() &&
         item->data(kPreferencesHeadingRole).toBool();
}

// The page of a list row: its index, -1 for a heading or no row. A list
// whose rows carry no index (one row per page) has the row's own.
inline int preferencesPageOfRow(const QListWidget* list, int row) {
  const QListWidgetItem* item = list != nullptr ? list->item(row) : nullptr;
  if (item == nullptr) {
    return -1;
  }
  const QVariant page = item->data(kPreferencesPageIndexRole);
  if (page.isValid()) {
    return page.toInt();
  }
  return preferencesRowIsHeading(list, row) ? -1 : row;
}

// The list row of a page, -1 when the list has none.
inline int preferencesRowOfPage(const QListWidget* list, int page) {
  if (list == nullptr || page < 0) {
    return -1;
  }
  for (int row = 0; row < list->count(); ++row) {
    if (preferencesPageOfRow(list, row) == page) {
      return row;
    }
  }
  return -1;
}

// The page of the list's current row, -1 for none.
inline int preferencesCurrentPage(const QListWidget* list) {
  return list != nullptr ? preferencesPageOfRow(list, list->currentRow()) : -1;
}

} // namespace mitcad
