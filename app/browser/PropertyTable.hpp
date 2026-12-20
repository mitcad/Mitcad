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
#pragma once

#include <functional>
#include <utility>

#include <QAbstractItemView>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QModelIndex>
#include <QPainter>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTreeWidget>
#include <QTreeWidgetItem>

#include "../framework/PanelTree.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {

// F2 edits the current row's value, as double-click does.
class PropertyTable : public QTreeWidget {
public:
  explicit PropertyTable(std::function<void(QTreeWidgetItem*, int)> edit) : m_edit(std::move(edit)) {
    // Levels, their sets and the properties fold: a tree's indentation.
    panel::setCompactIndentation(this, panel::Indent::Tree);
    // Every column's cells without the style's selection; a column with a
    // delegate of its own (Value) paints so too.
    setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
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
    QTreeWidget::keyPressEvent(event);
  }
  // Typing a key's first letters goes to its row by its name (the first
  // column), also after a click in the Value column made a value the
  // current cell: Qt's search looks in the current cell's column, where no
  // name is, and the row out of sight stayed there (0.66.0-rc1).
  void keyboardSearch(const QString& search) override {
    const QModelIndex current = currentIndex();
    if (current.isValid() && current.column() != 0) {
      selectionModel()->setCurrentIndex(current.siblingAtColumn(0), QItemSelectionModel::NoUpdate);
    }
    QTreeWidget::keyboardSearch(search);
  }

private:
  std::function<void(QTreeWidgetItem*, int)> m_edit;
};

} // namespace mitcad
