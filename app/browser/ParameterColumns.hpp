// SPDX-License-Identifier: MIT
// Edit Parameters' column widths (mitcad#5572, docs/ui-conventions.md,
// 6 Lists and trees): every column keeps its header's room, the numeric
// columns are as wide as their header and values need, and Comment takes
// the table's free width. Name, Expression and Value are as wide as their
// longest text needs (mitcad#5632): Name and Value up to a most each, and
// Expression whole while Comment has room. Short of room, Name stays whole
// longest and Expression and Comment share what is left beside it; still
// short, the slider and then the limits are hidden before Name is cut
// (mitcad#6031). Plain Qt Widgets, so that app.unit measures the table as
// the dialog lays it out.
#pragma once

#include <vector>

#include <qnamespace.h>

class QFontMetrics;
class QHeaderView;
class QTreeWidget;

namespace mitcad {

// The dialog's default width (ParametersDialog's first size).
constexpr int kParametersDialogWidth = 1200;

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

// Edit Parameters' widths in `room` pixels (mitcad#5632) from its columns'
// rooms, indexed by parameter_columns, Expression's and Comment's wanted
// widths their longest texts: each column its wanted width when they fit,
// Comment taking the rest. Short of room, first the slider and the other
// short columns narrow towards their least, in proportion to how far each
// can go; then Expression and Comment share what is left beside Name: each
// up to its longest text, an equal share otherwise, the share one of them
// does not need going to the other, neither below its least. When Name
// is still not whole, the columns with a `hideStages` entry above 0 are
// hidden, stage by stage (mitcad#6031: the slider at 1, the limits and
// Strict at 2), a hidden column's width 0, until Name is whole beside the
// rest; only when all of them are hidden and every other column is at its
// least does Name narrow towards its own (docs/ui-conventions.md, 6 Lists
// and trees: names readable before secondary details; a name is cut only
// when it alone is wider than the room left). Narrower than all the least
// widths together: each its least (the table scrolls sideways).
std::vector<int> shareParameterRooms(int room, const std::vector<ColumnRoom>& rooms,
                                     const std::vector<int>& hideStages = {});

// Lays out Edit Parameters' columns in `room` pixels (the table's viewport
// width), `sortColumn` the column the rows are sorted by (-1 for none), by
// shareParameterRooms: Name, Expression and Value want their longest text
// (Name and Value up to a most each), the limits' columns theirs, Comment
// its longest comment and the rest. Short of room the slider, then the
// limits with Strict are hidden before Name is cut (mitcad#6031), never
// the sorted column or its group. `keepWidths`: the widths the user
// dragged stay and only Comment follows them, and a column the fitting hid
// comes back once the room has it again. Comment never gets less than its
// header's room. `kept` (mitcad#6043): widths the user dragged in an
// earlier Parameters window, indexed by parameter_columns (0 or missing
// for none): each such column wants its width, and narrows below it only
// as any column does in a window too narrow for all (shareParameterRooms;
// a dragged slider or limit is hidden there like any other, and shown
// again at its dragged width); Comment takes the free width as before.
void fitParameterColumns(QTreeWidget* table, int room, int sortColumn, bool keepWidths,
                         const std::vector<int>& kept = {});

// The width all columns want together (the room before the first show),
// with the `kept` widths as fitParameterColumns takes them.
int wantedParameterColumnsWidth(QTreeWidget* table, int sortColumn, const std::vector<int>& kept = {});

// The linked design's parameter a driven dimension of a linked projection
// measures (mitcad#5756), in its row's Name cell: the read-only text shown
// beside the local name ("from Tube_Diameter"), in TextSecondary, a gap
// after it. The Name column's width counts it in (widestCellText), and the
// cell's editor gets only the local name.
constexpr int kParameterSourceRole = Qt::UserRole + 90;

// The gap between a Name cell's local name and its source text.
int parameterSourceGap(const QFontMetrics& metrics);

} // namespace mitcad
