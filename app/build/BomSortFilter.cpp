// SPDX-License-Identifier: MIT
#include "BomSortFilter.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include "../browser/NameMatcher.hpp"

namespace mitcad::build {
namespace {

// A piece of a cell's text for the natural order: a run of text, or a
// number (its value).
struct Piece {
  bool number = false;
  double value = 0.0;
  QString text;
};

bool isDigit(QChar c) { return c >= QLatin1Char('0') && c <= QLatin1Char('9'); }

// The cell's pieces. With `decimals`, a number may have a fraction (0.25)
// unless it is part of a dotted chain (1.2.10, an item or a version
// number), whose parts are numbers each.
QVector<Piece> piecesOf(const QString& cell, bool decimals) {
  QVector<Piece> pieces;
  const qsizetype size = cell.size();
  bool chain = false;
  qsizetype i = 0;
  while (i < size) {
    if (!isDigit(cell.at(i))) {
      qsizetype end = i;
      while (end < size && !isDigit(cell.at(end))) {
        ++end;
      }
      pieces.append({false, 0.0, cell.mid(i, end - i)});
      // A chain goes on over its dots only.
      if (end - i != 1 || cell.at(i) != QLatin1Char('.')) {
        chain = false;
      }
      i = end;
      continue;
    }
    qsizetype end = i;
    while (end < size && isDigit(cell.at(end))) {
      ++end;
    }
    // A fraction: digits, a dot and digits that no other dot and digit
    // follow.
    if (decimals && !chain && end + 1 < size && cell.at(end) == QLatin1Char('.') && isDigit(cell.at(end + 1))) {
      qsizetype fraction = end + 1;
      while (fraction < size && isDigit(cell.at(fraction))) {
        ++fraction;
      }
      const bool dotted = fraction + 1 < size && cell.at(fraction) == QLatin1Char('.') && isDigit(cell.at(fraction + 1));
      if (!dotted) {
        pieces.append({true, cell.mid(i, fraction - i).toDouble(), QString()});
        i = fraction;
        continue;
      }
      chain = true;
    }
    pieces.append({true, cell.mid(i, end - i).toDouble(), QString()});
    i = end;
  }
  return pieces;
}

int sign(double value) { return value < 0.0 ? -1 : (value > 0.0 ? 1 : 0); }

int compareText(const QString& a, const QString& b) {
  const int folded = QString::localeAwareCompare(a.toCaseFolded(), b.toCaseFolded());
  return folded != 0 ? sign(folded) : sign(QString::compare(a, b, Qt::CaseInsensitive));
}

int compareNatural(const QString& a, const QString& b, bool decimals) {
  const QVector<Piece> left = piecesOf(a, decimals);
  const QVector<Piece> right = piecesOf(b, decimals);
  for (qsizetype i = 0; i < left.size() && i < right.size(); ++i) {
    const Piece& l = left.at(i);
    const Piece& r = right.at(i);
    if (l.number && r.number) {
      if (l.value != r.value) {
        return l.value < r.value ? -1 : 1;
      }
    } else if (l.number != r.number) {
      return l.number ? -1 : 1; // a number before a text
    } else if (const int text = compareText(l.text, r.text); text != 0) {
      return text;
    }
  }
  return left.size() == right.size() ? 0 : (left.size() < right.size() ? -1 : 1);
}

// The cell as a typed number, when it is one.
bool numberOf(const QString& cell, double& value) {
  bool ok = false;
  value = cell.toDouble(&ok);
  return ok;
}

QString cellOf(const QVector<QStringList>& rows, int row, int column) {
  return column < 0 ? QString() : rows.at(row).value(column).trimmed();
}

} // namespace

BomOrder nextBomOrder(BomOrder order) {
  switch (order) {
  case BomOrder::None:
    return BomOrder::Ascending;
  case BomOrder::Ascending:
    return BomOrder::Descending;
  case BomOrder::Descending:
    break;
  }
  return BomOrder::None;
}

int compareBomCells(const QString& a, const QString& b, BomColumnKind kind) {
  const QString left = a.trimmed();
  const QString right = b.trimmed();
  if (left.isEmpty() || right.isEmpty()) {
    return left.isEmpty() == right.isEmpty() ? 0 : (left.isEmpty() ? 1 : -1);
  }
  switch (kind) {
  case BomColumnKind::Number: {
    double x = 0.0;
    double y = 0.0;
    const bool leftNumber = numberOf(left, x);
    const bool rightNumber = numberOf(right, y);
    if (leftNumber && rightNumber) {
      return x < y ? -1 : (x > y ? 1 : 0);
    }
    if (leftNumber != rightNumber) {
      return leftNumber ? -1 : 1;
    }
    return compareNatural(left, right, true);
  }
  case BomColumnKind::Outline:
    return compareNatural(left, right, false);
  case BomColumnKind::Text:
    break;
  }
  return compareNatural(left, right, true);
}

BomShown presentBomRows(const QVector<QStringList>& rows, const QVector<int>& levels,
                        const QVector<BomColumnKind>& kinds, int sortColumn, BomOrder order,
                        const QStringList& filters) {
  const int count = static_cast<int>(rows.size());
  // Each row's parent (-1 at the top) and children, from the levels.
  QVector<int> parent(count, -1);
  QVector<QVector<int>> children(count);
  QVector<int> top;
  {
    QVector<int> open; // the rows above, one per level
    for (int r = 0; r < count; ++r) {
      const int level = std::max(1, levels.value(r, 1));
      while (!open.isEmpty() && std::max(1, levels.value(open.last(), 1)) >= level) {
        open.removeLast();
      }
      if (open.isEmpty()) {
        top.append(r);
      } else {
        parent[r] = open.last();
        children[open.last()].append(r);
      }
      open.append(r);
    }
  }
  // The filters: a row matches when every one does; a match's parents are
  // kept with it.
  QVector<NameMatcher> matchers;
  QVector<int> filtered;
  for (int c = 0; c < filters.size(); ++c) {
    if (!filters.at(c).trimmed().isEmpty()) {
      matchers.append(NameMatcher(filters.at(c)));
      filtered.append(c);
    }
  }
  QVector<bool> matches(count, true);
  QVector<bool> kept(count, matchers.isEmpty());
  if (!matchers.isEmpty()) {
    for (int r = 0; r < count; ++r) {
      for (int f = 0; f < matchers.size() && matches[r]; ++f) {
        matches[r] = matchers.at(f).matches(cellOf(rows, r, filtered.at(f)));
      }
      if (matches[r]) {
        for (int up = r; up >= 0 && !kept[up]; up = parent[up]) {
          kept[up] = true;
        }
      }
    }
  }
  // The sort among siblings.
  const bool sorted = order != BomOrder::None && sortColumn >= 0;
  const BomColumnKind kind = kinds.value(sortColumn, BomColumnKind::Text);
  const auto sortSiblings = [&](QVector<int>& siblings) {
    if (!sorted) {
      return;
    }
    std::stable_sort(siblings.begin(), siblings.end(), [&](int a, int b) {
      const QString left = cellOf(rows, a, sortColumn);
      const QString right = cellOf(rows, b, sortColumn);
      // Empty cells last in both directions.
      if (left.isEmpty() != right.isEmpty()) {
        return right.isEmpty();
      }
      const int compared = compareBomCells(left, right, kind);
      return order == BomOrder::Ascending ? compared < 0 : compared > 0;
    });
  };
  BomShown shown;
  std::function<void(QVector<int>)> place = [&](QVector<int> siblings) {
    sortSiblings(siblings);
    for (const int r : std::as_const(siblings)) {
      if (!kept[r]) {
        continue;
      }
      shown.rows.append(r);
      shown.context.append(!matches[r]);
      place(children[r]);
    }
  };
  place(top);
  return shown;
}

ListTable shownBomTable(const ListTable& table, const BomShown& shown) {
  ListTable result;
  result.heading = table.heading;
  result.columns = table.columns;
  result.nameColumn = table.nameColumn;
  for (const int r : shown.rows) {
    if (r < 0 || r >= table.rows.size()) {
      continue;
    }
    result.rows.append(table.rows.at(r));
    result.tooltips.append(table.tooltips.value(r));
    // The CSV's own texts of the row (mitcad#4791), when it has them.
    if (table.csvRows.size() == table.rows.size()) {
      result.csvRows.append(table.csvRows.at(r));
    }
  }
  return result;
}

} // namespace mitcad::build
