// SPDX-License-Identifier: MIT
// A table of cells (a QTableWidget) whose selected rows are the inset
// translucent band of the accent across the row (mitcad#5620,
// docs/ui-conventions.md, States), as the tables a QTreeView draws have it
// (paintTableRowBand: Edit Parameters, Property Sets), not the style's
// square highlight. A QTableView has no drawRow, so the view paints the
// bands under its cells itself, before its own painting, and draws the
// cells with the style's highlight and accent transparent and the
// highlighted text the text colour (initViewItemOption); every column's
// cells are painted without the selected state (TableCellDelegate), so
// that a style with selection colours of its own does not show them
// either. The band spans the table's columns, so it scrolls with them.
// The band marks rows, never a cell, so Space acts on the selected rows
// whichever cell is current (setSpaceAction, mitcad#5853).
// The Annotations window's table is one (view/AnnotationsWindow.cpp); the
// unit test annotation_table_band (app.unit) paints a selected row on a
// palette whose highlight is pure red.
#pragma once

#include <algorithm>
#include <functional>
#include <utility>

#include <QAbstractItemView>
#include <QHeaderView>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QRectF>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTableWidget>
#include <QWidget>

#include "WindowStyle.hpp"

namespace mitcad {

class BandTableWidget : public QTableWidget {
public:
  BandTableWidget(int rows, int columns, QWidget* parent = nullptr) : QTableWidget(rows, columns, parent) {
    setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
  }

  // What Space does to the selected rows (mitcad#5853), instead of ticking
  // the current cell's check box, which has no mark: the same in every
  // column, once per press (not again while the key is held). With no row
  // selected Space selects the current one, so that its band shows what the
  // next Space changes. Space with Ctrl, Shift, Alt or Meta, and Space in a
  // cell being edited, stay the table's.
  void setSpaceAction(std::function<void()> action) { m_spaceAction = std::move(action); }

  // The band of a selected `row` in the viewport's coordinates: the row's
  // height less 1 px above and below, the columns' width less
  // panel::kRowInset at each side. Empty for a row that is not selected or
  // not shown.
  QRectF rowBand(int row) const {
    if (row < 0 || row >= rowCount() || isRowHidden(row) || selectionModel() == nullptr ||
        !selectionModel()->rowIntersectsSelection(row, rootIndex())) {
      return QRectF();
    }
    const int left = -horizontalHeader()->offset();
    const int width = horizontalHeader()->length() - 2 * panel::kRowInset;
    const int height = rowHeight(row) - 2;
    if (width <= 0 || height <= 0) {
      return QRectF();
    }
    return QRectF(left + panel::kRowInset, rowViewportPosition(row) + 1, width, height);
  }

protected:
  void keyPressEvent(QKeyEvent* event) override {
    const bool plain = (event->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
    if (!m_spaceAction || event->key() != Qt::Key_Space || !plain || state() == QAbstractItemView::EditingState ||
        selectionModel() == nullptr) {
      QTableWidget::keyPressEvent(event);
      return;
    }
    event->accept();
    if (event->isAutoRepeat()) {
      return;
    }
    if (selectionModel()->hasSelection()) {
      m_spaceAction();
    } else if (currentIndex().isValid()) {
      selectionModel()->select(currentIndex(), QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
    }
  }

  void initViewItemOption(QStyleOptionViewItem* option) const override {
    QTableWidget::initViewItemOption(option);
    for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
      option->palette.setColor(group, QPalette::Highlight, Qt::transparent);
      option->palette.setColor(group, QPalette::Accent, Qt::transparent);
      option->palette.setColor(group, QPalette::HighlightedText, option->palette.color(group, QPalette::Text));
    }
  }

  void paintEvent(QPaintEvent* event) override {
    {
      // The bands of the selected rows in the part to paint, under the
      // cells the table paints next.
      QPainter painter(viewport());
      const QRect area = event->rect();
      const int count = rowCount();
      int first = verticalHeader()->visualIndexAt(area.top());
      int last = verticalHeader()->visualIndexAt(area.bottom());
      first = first < 0 ? 0 : first;
      last = last < 0 ? count - 1 : std::min(last, count - 1);
      for (int visual = first; visual <= last; ++visual) {
        const QRectF band = rowBand(verticalHeader()->logicalIndex(visual));
        if (!band.isEmpty()) {
          paintRowBand(&painter, band, isActiveWindow());
        }
      }
    }
    QTableWidget::paintEvent(event);
  }

private:
  std::function<void()> m_spaceAction;
};

} // namespace mitcad
