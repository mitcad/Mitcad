// SPDX-License-Identifier: MIT
// Edit Parameters' column widths (mitcad#5572, docs/ui-conventions.md,
// 6 Lists and trees): every column keeps its header's room, the numeric
// columns are as wide as their header and values need, and Comment takes
// the table's free width. Name, Expression and Value are as wide as their
// longest text needs, up to a most each (mitcad#5632). Plain Qt Widgets,
// so that app.unit measures the table as the dialog lays it out.
#pragma once

#include <vector>

#include <qnamespace.h>

class QFontMetrics;
class QHeaderView;
class QTreeWidget;

namespace mitcad {

// The dialog's default width (ParametersDialog's first size).
constexpr int kParametersDialogWidth = 1200;

// The width Comment wants before the other columns narrow (a comment's
// first words); in a wider table it takes all the free width.
constexpr int kParametersCommentWanted = 160;

// The table's columns, in ParametersDialog::Column's order (the dialog
// checks the two agree).
namespace parameter_columns {
enum : int { Name, Unit, Expression, Value, Comment, Favorite, Min, Max, Step, Strict, Slider, Delete, Count };
} // namespace parameter_columns

// A column's widths: the one it wants, and the least it is narrowed to.
struct ColumnRoom {
  int wanted = 0;
  int least = 0;
};

// The widths of `columns` in a table `room` pixels wide: each its wanted
// width when they fit; otherwise each narrowed towards its least width in
// proportion to how far it can go. The column `freeColumn` takes what is
// left, never less than its own share. Narrower than all the least widths
// together: each its least width (the table scrolls sideways).
std::vector<int> fitColumnRooms(int room, const std::vector<ColumnRoom>& columns, int freeColumn);

// The width `header`'s section `column` needs to show its label whole: its
// text and icon in the bold font a highlighted section uses, with the
// style's margins, and the sort indicator's room when `sorted`.
int headerLabelWidth(const QHeaderView* header, int column, bool sorted);

// The width the widest text of `tree`'s cells in `column` needs, with the
// cell's margins, its icon and check box, and in the tree's first column
// the row's indentation (mitcad#5632), over every row (also folded and
// scrolled out of sight); 0 when no cell has text.
int widestCellText(QTreeWidget* tree, int column);

// The width `column`'s texts need as Edit Parameters draws them
// (mitcad#5632): its numbers on one decimal axis (DecimalAlign, mitcad#566)
// and its other texts as they are, with the cell's margins; 0 when no cell
// has text.
int widestAlignedText(QTreeWidget* tree, int column);

// Edit Parameters' header: a label cut by a narrow section ends in "…",
// Comment's width is set by fitParameterColumns, the delete buttons'
// column is an icon's width, also the delete icon the dialog puts in its
// header (mitcad#5632).
void setUpParameterHeader(QTreeWidget* table);

// Lays out Edit Parameters' columns in `room` pixels (the table's viewport
// width), `sortColumn` the column the rows are sorted by (-1 for none).
// Name, Expression and Value want their longest text (whole at the
// dialog's default width for the formulas a design usually has), the
// limits' columns theirs, Comment kParametersCommentWanted and the rest.
// `keepWidths`: the widths the user dragged stay and only Comment follows
// them. Comment never gets less than its header's room.
void fitParameterColumns(QTreeWidget* table, int room, int sortColumn, bool keepWidths);

// The width all columns want together (the room before the first show).
int wantedParameterColumnsWidth(QTreeWidget* table, int sortColumn);

// The linked design's parameter a driven dimension of a linked projection
// measures (mitcad#5756), in its row's Name cell: the read-only text shown
// beside the local name ("from Tube_Diameter"), in TextSecondary, a gap
// after it. The Name column's width counts it in (widestCellText), and the
// cell's editor gets only the local name.
constexpr int kParameterSourceRole = Qt::UserRole + 90;

// The gap between a Name cell's local name and its source text.
int parameterSourceGap(const QFontMetrics& metrics);

} // namespace mitcad
