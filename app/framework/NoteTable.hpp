// SPDX-License-Identifier: MIT
// A table in a panel's note row (InputNote::table, mitcad#6123: a flow
// study's numbers, and its kept results side by side; app/simulate/README.md,
// "Tables in panels"): a line's name at the left, always in sight, and a
// cell for each column, scrolled sideways when the panel is narrower. Read
// only. NoteRow shows it between the note's notice and its chart. Plain Qt
// Core, so that a unit test reads it.
#pragma once

#include <vector>

#include <QString>
#include <QStringList>

namespace mitcad {

struct NoteTable {
  struct Line {
    QString name;
    // One for each column.
    QStringList cells;
    // Set apart as a line whose values the reader must mind (a setting that
    // differs between results): its name in bold, `tooltip` saying why.
    bool marked = false;
    QString tooltip;
  };
  // The columns' headings; empty: no heading row (one column of values).
  QStringList columns;
  std::vector<Line> lines;
  // Each column holds numbers of one unit, named in its heading: they stand
  // on the column's decimal axis (browser/DecimalAlignDelegate, mitcad#6998:
  // the force over the movement), whatever decimals each has. Off: the cells
  // at their column's right edge, as for columns whose unit changes by line.
  bool decimalAxis = false;

  bool isEmpty() const { return lines.empty(); }
  bool operator==(const NoteTable& other) const;
  bool operator!=(const NoteTable& other) const { return !(*this == other); }
};

// The table in one line for the log and the screen readers: "Result 1 |
// Now; Pitch: 120 mm | 140 mm; Thrust: 7.1 N | 8.2 N", a marked line's name
// after "≠ ".
QString tableLog(const NoteTable& table);

} // namespace mitcad
