// SPDX-License-Identifier: MIT
// The Property Sets window's table (browser/PropertySetsDialog.cpp): a tree
// of levels, sets and properties in four columns (Property, Value, Type,
// Source). A selected row is the inset translucent band of the accent
// across the table (mitcad#5606, docs/ui-conventions.md, States), as Edit
// Parameters' rows are, not the style's square highlight: drawRow paints it
// through paintTableRowBand and every column's cells are painted without
// the selected state (TableCellDelegate; the Value column's own delegate
// does the same). The unit test property_table_band (app.unit) paints a
// selected row on a palette whose highlight is pure red.
// Several rows are selected as in Edit Parameters (mitcad#7004): Ctrl+click
// (Cmd+click on macOS) and Shift+click; the unit test property_table_rows
// covers the keys and the double-click on one of them.
#pragma once

#include <algorithm>
#include <functional>
#include <utility>

#include <QAbstractItemView>
#include <QApplication>
#include <QEvent>
#include <QItemSelection>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QList>
#include <QModelIndex>
#include <QMouseEvent>
#include <QPainter>
#include <QPersistentModelIndex>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVariantList>
#include <QWidget>

#include "../framework/PanelTree.hpp"
#include "../framework/WindowStyle.hpp"
#include "../platform/NativeDialogs.hpp"

namespace mitcad {

// F2 edits the current row's value, as double-click does; Delete (Backspace
// too on macOS, whose keyboards call it Delete) runs `remove` for the
// selected rows (mitcad#7004).
class PropertyTable : public QTreeWidget {
public:
  explicit PropertyTable(std::function<void(QTreeWidgetItem*, int)> edit, std::function<void()> remove = {})
      : m_edit(std::move(edit)), m_remove(std::move(remove)) {
    setSelectionMode(QAbstractItemView::ExtendedSelection);
    // Levels, their sets and the properties fold: a tree's indentation.
    panel::setCompactIndentation(this, panel::Indent::Tree);
    // Every column's cells without the style's selection; a column with a
    // delegate of its own (Value) paints so too.
    setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
    // The AppKit frontend's table sends these keys here.
    if (m_remove) {
      setProperty(NativeModelKeysProperty, QVariantList{int(Qt::Key_Delete), int(Qt::Key_Backspace)});
    }
  }

  QModelIndex indexOf(const QTreeWidgetItem* item, int column) const { return indexFromItem(item, column); }
  QTreeWidgetItem* itemOf(const QModelIndex& index) const { return itemFromIndex(index); }
  // The view's option of a cell, as it gives it to the delegate.
  QStyleOptionViewItem cellOption(const QModelIndex& index) const {
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = visualRect(index);
    return option;
  }
  // The rows given selected, no other; the current row stays.
  void selectRows(const QList<QPersistentModelIndex>& rows) {
    QItemSelection selection;
    for (const QPersistentModelIndex& row : rows) {
      if (row.isValid()) {
        const QModelIndex index(row);
        selection.select(index, index);
      }
    }
    selectionModel()->select(selection, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
  }
  // Whether a release of the left button on the row of `index` is a click
  // on it: pressed on that row, without the keys that select. Ctrl+click,
  // Shift+click and a drag over rows select and open nothing (mitcad#7004).
  bool clickedOn(const QMouseEvent* release, const QModelIndex& index) const {
    return selectsAlone(release) && (!m_pressed.isValid() || m_pressed == index.siblingAtColumn(0));
  }

protected:
  // A selected row, a level's, a set's or a property's, as the band.
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QTreeWidget::drawRow(painter, paintTableRowBand(painter, this, option, index), index);
  }

  void keyPressEvent(QKeyEvent* event) override {
    if (event->key() == Qt::Key_F2 && currentItem() != nullptr && state() != QAbstractItemView::EditingState) {
      m_edit(currentItem(), 1);
      return;
    }
    if (removes(event)) {
      m_remove();
      return;
    }
    QTreeWidget::keyPressEvent(event);
  }
  bool event(QEvent* event) override {
    // The table's own key, before a shortcut.
    if (event->type() == QEvent::ShortcutOverride && removes(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    return QTreeWidget::event(event);
  }
  // A double-click on one of several selected rows edits them together
  // (mitcad#7004), but its first click selects that row alone, as a click
  // does: the rows selected at the press are kept for it.
  void mousePressEvent(QMouseEvent* event) override {
    const QModelIndex row = indexAt(event->position().toPoint()).siblingAtColumn(0);
    m_pressed = row;
    m_together.clear();
    m_editedTogether = false;
    if (event->button() == Qt::LeftButton && selectsAlone(event) && row.isValid() && selectionModel()->isSelected(row)) {
      const QModelIndexList rows = selectionModel()->selectedRows();
      if (rows.size() > 1) {
        for (const QModelIndex& one : rows) {
          m_together.append(QPersistentModelIndex(one));
        }
      }
    }
    QTreeWidget::mousePressEvent(event);
  }
  void mouseDoubleClickEvent(QMouseEvent* event) override {
    const QModelIndex row = indexAt(event->position().toPoint()).siblingAtColumn(0);
    if (event->button() == Qt::LeftButton && selectsAlone(event) && row.isValid() && m_pressed == row &&
        !m_together.isEmpty()) {
      selectRows(m_together);
      m_editedTogether = true;
    }
    QTreeWidget::mouseDoubleClickEvent(event);
  }
  void mouseReleaseEvent(QMouseEvent* event) override {
    QTreeWidget::mouseReleaseEvent(event);
    // The double-click's release selects its row alone too.
    if (std::exchange(m_editedTogether, false)) {
      const QList<QPersistentModelIndex> rows = std::exchange(m_together, {});
      if (std::any_of(rows.cbegin(), rows.cend(), [](const QPersistentModelIndex& one) { return one.isValid(); })) {
        selectRows(rows);
      }
    }
  }
  // Typing a key's first letters goes to its row by its name (the first
  // column), also after a click in the Value column made a value the
  // current cell: Qt's search looks in the current cell's column, where no
  // name is, and the row out of sight stayed there (0.66.0-rc1).
  // The row found is the one selected, as with the arrow keys: Qt only
  // makes it current where several rows can be selected (mitcad#7004).
  void keyboardSearch(const QString& search) override {
    const QModelIndex current = currentIndex();
    const QPersistentModelIndex before(current.siblingAtColumn(0));
    if (current.isValid() && current.column() != 0) {
      selectionModel()->setCurrentIndex(current.siblingAtColumn(0), QItemSelectionModel::NoUpdate);
    }
    QTreeWidget::keyboardSearch(search);
    const QModelIndex found = currentIndex().siblingAtColumn(0);
    if (found.isValid() && before != found) {
      // The view's own current row, where Shift+Down starts its range, then
      // that row alone, also when Shift is held for a capital letter.
      setCurrentIndex(found);
      selectRows({QPersistentModelIndex(found)});
    }
  }

private:
  static bool selectsAlone(const QMouseEvent* event) {
    return !(event->modifiers() & (Qt::ControlModifier | Qt::ShiftModifier));
  }
  // Delete without modifiers, not while a value is edited: a choice's box
  // lies in the table and passes on the keys it does not take.
  bool removes(const QKeyEvent* event) const {
    if (!m_remove || state() == QAbstractItemView::EditingState) {
      return false;
    }
    bool remove = event->key() == Qt::Key_Delete;
#ifdef Q_OS_MACOS
    remove = remove || event->key() == Qt::Key_Backspace;
#endif
    Qt::KeyboardModifiers modifiers = event->modifiers();
    modifiers.setFlag(Qt::KeypadModifier, false);
    const QWidget* focus = QApplication::focusWidget();
    return remove && modifiers == Qt::NoModifier && (focus == nullptr || !viewport()->isAncestorOf(focus));
  }

  std::function<void(QTreeWidgetItem*, int)> m_edit;
  std::function<void()> m_remove;
  QPersistentModelIndex m_pressed;         // the row of the last press
  QList<QPersistentModelIndex> m_together; // the rows selected at it, several
  bool m_editedTogether = false;           // a double-click on them, not released yet
};

} // namespace mitcad
