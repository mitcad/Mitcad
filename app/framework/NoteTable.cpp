// SPDX-License-Identifier: MIT
// A table in a panel's note row (mitcad#6123): see NoteTable.hpp.
#include "NoteTable.hpp"

#include <algorithm>

namespace mitcad {

bool NoteTable::operator==(const NoteTable& other) const {
  return columns == other.columns && decimalAxis == other.decimalAxis &&
         std::equal(lines.begin(), lines.end(), other.lines.begin(), other.lines.end(),
                    [](const Line& a, const Line& b) {
                      return a.name == b.name && a.cells == b.cells && a.marked == b.marked && a.tooltip == b.tooltip;
                    });
}

QString tableLog(const NoteTable& table) {
  if (table.isEmpty()) {
    return QStringLiteral("none");
  }
  QStringList parts;
  if (!table.columns.isEmpty()) {
    parts << table.columns.join(QStringLiteral(" | "));
  }
  for (const NoteTable::Line& line : table.lines) {
    parts << QStringLiteral("%1%2: %3").arg(line.marked ? QStringLiteral("≠ ") : QString(), line.name,
                                            line.cells.join(QStringLiteral(" | ")));
  }
  return parts.join(QStringLiteral("; "));
}

} // namespace mitcad
