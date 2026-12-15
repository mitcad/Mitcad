// SPDX-License-Identifier: MIT
#pragma once

// The Bill of Materials window's sorting and quick filters (mitcad#4627):
// which of the listed rows the table shows, in which order. The rows stay
// as the model listed them (BuildListsDialog's m_partRows and the table's
// rows are one order); what is shown is a list of their indices, so that
// an edit, a refresh or a product link always reaches the listed row
// whatever the screen order. Plain Qt Core.

#include <QString>
#include <QStringList>
#include <QVector>

#include "ListTables.hpp"

namespace mitcad::build {

// A column's sort, as its header shows it: Not sorted (the list's own
// order), Sorted A-Z, Sorted Z-A.
enum class BomOrder { None, Ascending, Descending };

// A header click's next state: Not sorted, A-Z, Z-A, then Not sorted again.
BomOrder nextBomOrder(BomOrder order);

// How a column's cells compare:
// - Number: a typed number (Quantity, Mass): by value; a cell that is no
//   number (Ref) after the numbers, as text;
// - Outline: item numbers (1, 2.1, 2.10): each dotted part by its value;
// - Text: case-insensitive, the numbers inside the text by their values
//   (Part 2 before Part 10, 0.5 kg before 1.25 kg).
// An empty cell is listed last whatever the direction.
enum class BomColumnKind { Text, Number, Outline };

// Below zero when `a` comes before `b` in A-Z, above when after, zero when
// they tie (a tie keeps the list's order).
int compareBomCells(const QString& a, const QString& b, BomColumnKind kind);

// What the table shows: the listed rows' indices in the screen order, and
// for each one whether it is there only as the parent of a row that
// matches the filters (the Structured view keeps a match's parents so that
// it can be told where it is).
struct BomShown {
  QVector<int> rows;
  QVector<bool> context;
};

// The rows shown of `rows` (the table's cells; `levels` each row's level
// in the Structured view, 1 at the top, empty or all 1 for a flat list):
// - filters: one text per column (empty: none), matched as Find in Design
//   matches names (NameMatcher: a case-insensitive substring, `*` and `?`
//   as wildcards) against the cell's text without its indentation; a row
//   is shown when every filter matches it, and in a structured list its
//   parents with it;
// - the sort: by column `sortColumn` of kind `kinds[sortColumn]` (Text
//   without one), a stable sort; in a structured list the rows under one
//   parent are sorted among themselves and each keeps what it holds under
//   it. BomOrder::None (or a column out of range) keeps the list's order.
BomShown presentBomRows(const QVector<QStringList>& rows, const QVector<int>& levels,
                        const QVector<BomColumnKind>& kinds, int sortColumn, BomOrder order,
                        const QStringList& filters);

// The table as shown (its rows and their tooltips in the screen order),
// for Copy, Save and Print.
ListTable shownBomTable(const ListTable& table, const BomShown& shown);

} // namespace mitcad::build
