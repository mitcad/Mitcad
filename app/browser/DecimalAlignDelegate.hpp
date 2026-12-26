// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <map>
#include <optional>
#include <vector>

#include <QFont>
#include <QPointer>
#include <QString>
#include <QStyledItemDelegate>

#include "DecimalAlign.hpp"

class QAbstractItemView;
class QAbstractItemModel;

namespace mitcad {

// Paints the numbers of some columns of an item view on one decimal axis
// per column (mitcad#566; any view and model since mitcad#4540: the
// Parameters tree, Design Tables' grid): the integer part ends at the
// axis, the decimal separator and the fraction follow it, and the units
// start on a line of their own after the longest fraction, in tabular
// digits. The cell's text stays what the model holds: selection, the focus
// frame, the tool tips and the in-place editor are the standard ones, which
// show the whole text. Texts that are not one number with an optional unit
// (names, formulas, refused entries) are painted as the standard delegate
// paints them. When a column is narrower than the block of its numbers,
// the cells are painted as standard, with an ellipsis. The block stands at
// the cell's left edge, or at its right edge in a cell aligned right (a
// table's numbers).
//
// The widths of a column's numbers are taken from all rows of the view's
// model, children included (hidden ones too, so that the axis stays when a
// filter changes) once per font; `invalidate` after the rows or their texts
// changed.
class DecimalAlignDelegate : public QStyledItemDelegate {
public:
  // `columns` are the columns this delegate is set for.
  DecimalAlignDelegate(QAbstractItemView* view, std::vector<int> columns);

  // The rows or their texts changed: measure again at the next paint.
  void invalidate();
  // The columns whose numbers it aligns now (a table whose columns
  // changed); measured again at the next paint.
  void setColumns(std::vector<int> columns);
  // A view's own cell style, applied to each cell's options before it is
  // painted (the Parameters cells' look); none by default.
  void setCellStyle(std::function<void(QStyleOptionViewItem*, const QModelIndex&)> style);

  // Where the parts of a cell's number are, in pixels from the cell's left
  // edge.
  struct Placement {
    int integerX = 0; // the first character of the integer part
    int axisX = 0;    // the decimal separator (the implied one of an integer)
    int unitX = -1;   // the unit; -1 for a number without one
  };

  // The placement of `text` in `column` for `font`; nothing when the text is
  // not a number, the column is not one of this delegate's, or its block
  // does not fit `cellWidth` (the cell is painted as standard then).
  // `alignment` the cell's: right puts the block at its right edge.
  std::optional<Placement> placement(const QString& text, int column, const QFont& font, int cellWidth,
                                     Qt::Alignment alignment = Qt::AlignLeft) const;

  // The width a cell of `column` needs to show the column's numbers on their
  // axis in `font`; 0 when it is not one of this delegate's or has none.
  int blockWidth(int column, const QFont& font) const;

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override;

private:
  // The tabular-digit font of `font`, and the columns' layouts measured with it.
  void measure(const QFont& font) const;
  // The column's texts in every row of `model` under `parent`.
  void collect(const QAbstractItemModel* model, const QModelIndex& parent, int column, std::vector<QString>* texts) const;
  int margin() const;

  QPointer<QAbstractItemView> m_view;
  std::vector<int> m_columns;
  std::function<void(QStyleOptionViewItem*, const QModelIndex&)> m_cellStyle;
  mutable bool m_valid = false;
  mutable QString m_fontKey;
  mutable std::map<int, DecimalColumn> m_layouts;
};

} // namespace mitcad
