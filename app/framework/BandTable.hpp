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
// The Annotations window's table is one (view/AnnotationsWindow.cpp); the
// unit test annotation_table_band (app.unit) paints a selected row on a
// palette whose highlight is pure red.
#pragma once

#include <algorithm>

#include <QHeaderView>
#include <QItemSelectionModel>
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
};

} // namespace mitcad
