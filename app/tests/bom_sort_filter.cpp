// SPDX-License-Identifier: MIT
// Sorting and quick filters of the Bill of Materials window (mitcad#4627):
// a header's three states (Not sorted, A-Z, Z-A, back to the list's
// order); masses and quantities by value, item numbers by their dotted
// parts, text case-insensitively with the numbers in it by value; empty
// cells last; ties in the list's order; the filters with Find in Design's
// substring, case and wildcard rules, combined over columns, a property
// column's too; a structured list sorted among siblings, each keeping what
// it holds, a match shown with its parents; the table as shown for Copy,
// Save and Print.
#include "UnitTests.hpp"
#include "build/BomSortFilter.hpp"

#include <cstdio>

#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "bom_sort_filter.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::build;

// The Parts only view's columns: Item, Quantity, Component, Mass (kg),
// Supplier, Part Number, and a property column Mark.
enum Column { kItem, kQuantity, kComponent, kMass, kSupplier, kPartNumber, kMark };

const QVector<BomColumnKind> kKinds{BomColumnKind::Outline, BomColumnKind::Number, BomColumnKind::Text,
                                    BomColumnKind::Number,  BomColumnKind::Text,   BomColumnKind::Text,
                                    BomColumnKind::Text};

QVector<QStringList> partsOnly() {
  return {
      {QStringLiteral("1"), QStringLiteral("2"), QStringLiteral("5-1448-11"), QStringLiteral("366.394"),
       QStringLiteral("Acme"), QString(), QStringLiteral("M-2")},
      {QStringLiteral("2"), QStringLiteral("1"), QStringLiteral("5-1448-12"), QStringLiteral("291.103"),
       QStringLiteral("Bolt Co"), QStringLiteral("P-7"), QString()},
      {QStringLiteral("3"), QStringLiteral("10"), QStringLiteral("5-1448-9"), QStringLiteral("42.021"),
       QStringLiteral("acme"), QString(), QStringLiteral("M-10")},
      {QStringLiteral("4"), QStringLiteral("Ref"), QStringLiteral("Cover plate"), QStringLiteral("7.888"),
       QString(), QStringLiteral("P-3"), QStringLiteral("m-1")},
      {QStringLiteral("5"), QStringLiteral("1"), QStringLiteral("5-1446-12"), QString(), QStringLiteral("Acme"),
       QString(), QString()},
  };
}

QVector<int> order(const QVector<QStringList>& rows, int column, BomOrder sort,
                   const QStringList& filters = QStringList(), const QVector<int>& levels = QVector<int>()) {
  return presentBomRows(rows, levels, kKinds, column, sort, filters).rows;
}

// One filter on `column`.
QStringList filterOn(int column, const QString& text) {
  QStringList filters(kMark + 1);
  filters[column] = text;
  return filters;
}

void stateTests() {
  CHECK(nextBomOrder(BomOrder::None) == BomOrder::Ascending);
  CHECK(nextBomOrder(BomOrder::Ascending) == BomOrder::Descending);
  CHECK(nextBomOrder(BomOrder::Descending) == BomOrder::None);
}

void compareTests() {
  // Numbers by value, not as text.
  CHECK(compareBomCells(QStringLiteral("2"), QStringLiteral("10"), BomColumnKind::Number) < 0);
  CHECK(compareBomCells(QStringLiteral("42.021"), QStringLiteral("366.394"), BomColumnKind::Number) < 0);
  CHECK(compareBomCells(QStringLiteral("7.888"), QStringLiteral("42.021"), BomColumnKind::Number) < 0);
  CHECK(compareBomCells(QStringLiteral("1.000"), QStringLiteral("1"), BomColumnKind::Number) == 0);
  // A Reference's Ref after the numbers; an empty cell after everything.
  CHECK(compareBomCells(QStringLiteral("Ref"), QStringLiteral("100"), BomColumnKind::Number) > 0);
  CHECK(compareBomCells(QString(), QStringLiteral("Ref"), BomColumnKind::Number) > 0);
  CHECK(compareBomCells(QStringLiteral(" "), QString(), BomColumnKind::Text) == 0);
  // Item numbers: each dotted part by its value.
  CHECK(compareBomCells(QStringLiteral("2.9"), QStringLiteral("2.10"), BomColumnKind::Outline) < 0);
  CHECK(compareBomCells(QStringLiteral("2.1"), QStringLiteral("2.10"), BomColumnKind::Outline) < 0);
  CHECK(compareBomCells(QStringLiteral("9"), QStringLiteral("10"), BomColumnKind::Outline) < 0);
  CHECK(compareBomCells(QStringLiteral("2"), QStringLiteral("2.1"), BomColumnKind::Outline) < 0);
  // Text: case-insensitive, its numbers by value.
  CHECK(compareBomCells(QStringLiteral("5-1448-9"), QStringLiteral("5-1448-11"), BomColumnKind::Text) < 0);
  CHECK(compareBomCells(QStringLiteral("Part 2"), QStringLiteral("part 10"), BomColumnKind::Text) < 0);
  CHECK(compareBomCells(QStringLiteral("bracket"), QStringLiteral("Rail"), BomColumnKind::Text) < 0);
  CHECK(compareBomCells(QStringLiteral("Acme"), QStringLiteral("acme"), BomColumnKind::Text) == 0);
  CHECK(compareBomCells(QStringLiteral("0.5 kg"), QStringLiteral("1.25 kg"), BomColumnKind::Text) < 0);
  CHECK(compareBomCells(QStringLiteral("0.094 kg"), QStringLiteral("0.1 kg"), BomColumnKind::Text) < 0);
  // A dotted chain in text is no fraction.
  CHECK(compareBomCells(QStringLiteral("v1.2.9"), QStringLiteral("v1.2.10"), BomColumnKind::Text) < 0);
}

void sortTests() {
  const QVector<QStringList> rows = partsOnly();
  // Not sorted: the list's order.
  CHECK(order(rows, kMass, BomOrder::None) == (QVector<int>{0, 1, 2, 3, 4}));
  CHECK(order(rows, -1, BomOrder::Ascending) == (QVector<int>{0, 1, 2, 3, 4}));
  // Masses by value; the row without one last in both directions.
  CHECK(order(rows, kMass, BomOrder::Ascending) == (QVector<int>{3, 2, 1, 0, 4}));
  CHECK(order(rows, kMass, BomOrder::Descending) == (QVector<int>{0, 1, 2, 3, 4}));
  // Quantities by value, Ref after them; equal ones in the list's order in
  // both directions.
  CHECK(order(rows, kQuantity, BomOrder::Ascending) == (QVector<int>{1, 4, 0, 2, 3}));
  CHECK(order(rows, kQuantity, BomOrder::Descending) == (QVector<int>{3, 2, 0, 1, 4}));
  // Components as text, their numbers by value.
  CHECK(order(rows, kComponent, BomOrder::Ascending) == (QVector<int>{4, 2, 0, 1, 3}));
  CHECK(order(rows, kComponent, BomOrder::Descending) == (QVector<int>{3, 1, 0, 2, 4}));
  // Suppliers case-insensitively: Acme and acme tie; the empty one last.
  CHECK(order(rows, kSupplier, BomOrder::Ascending) == (QVector<int>{0, 2, 4, 1, 3}));
  CHECK(order(rows, kSupplier, BomOrder::Descending) == (QVector<int>{1, 0, 2, 4, 3}));
  // A property column.
  CHECK(order(rows, kMark, BomOrder::Ascending) == (QVector<int>{3, 0, 2, 1, 4}));
  CHECK(order(rows, kMark, BomOrder::Descending) == (QVector<int>{2, 0, 3, 1, 4}));
  // Item numbers.
  CHECK(order(rows, kItem, BomOrder::Descending) == (QVector<int>{4, 3, 2, 1, 0}));
}

void filterTests() {
  const QVector<QStringList> rows = partsOnly();
  // A substring, case-insensitive.
  CHECK(order(rows, -1, BomOrder::None, filterOn(kSupplier, QStringLiteral("ACME"))) == (QVector<int>{0, 2, 4}));
  CHECK(order(rows, -1, BomOrder::None, filterOn(kComponent, QStringLiteral("plate"))) == (QVector<int>{3}));
  // `?` one character, `*` any; anywhere in the cell, as Find in Design.
  CHECK(order(rows, -1, BomOrder::None, filterOn(kComponent, QStringLiteral("1448-1?"))) == (QVector<int>{0, 1}));
  CHECK(order(rows, -1, BomOrder::None, filterOn(kComponent, QStringLiteral("5-*-12"))) == (QVector<int>{1, 4}));
  CHECK(order(rows, -1, BomOrder::None, filterOn(kComponent, QStringLiteral("*"))) == (QVector<int>{0, 1, 2, 3, 4}));
  // A property column; a text that matches nothing shows nothing.
  CHECK(order(rows, -1, BomOrder::None, filterOn(kMark, QStringLiteral("m-1"))) == (QVector<int>{2, 3}));
  CHECK(order(rows, -1, BomOrder::None, filterOn(kMark, QStringLiteral("x"))).isEmpty());
  // An empty filter is none; spaces around a text do not count.
  CHECK(order(rows, -1, BomOrder::None, filterOn(kMark, QStringLiteral("  "))).size() == 5);
  CHECK(order(rows, -1, BomOrder::None, filterOn(kSupplier, QStringLiteral(" bolt "))) == (QVector<int>{1}));
  // Filters combine: every one must match.
  QStringList both = filterOn(kSupplier, QStringLiteral("acme"));
  both[kComponent] = QStringLiteral("1448");
  CHECK(order(rows, -1, BomOrder::None, both) == (QVector<int>{0, 2}));
  // Filtered and sorted together.
  CHECK(order(rows, kMass, BomOrder::Ascending, both) == (QVector<int>{2, 0}));
  CHECK(order(rows, kMass, BomOrder::Descending, both) == (QVector<int>{0, 2}));
  // No row shown is marked as only a parent in a flat list.
  const BomShown shown = presentBomRows(rows, {}, kKinds, -1, BomOrder::None, both);
  CHECK(shown.context == (QVector<bool>{false, false}));
}

// A structured list: Base; Frame holding Rail and Plate, Plate holding a
// Bolt; Cover. The component indented by its level as the table shows it.
QVector<QStringList> structured(QVector<int>& levels) {
  levels = {1, 1, 2, 2, 3, 1};
  const auto row = [](const char* item, const char* quantity, const char* name, const char* mass) {
    return QStringList{QLatin1String(item), QLatin1String(quantity), QLatin1String(name), QLatin1String(mass),
                       QString(),           QString(),               QString()};
  };
  return {row("1", "1", "Base", "3.000"),          row("2", "1", "Frame", "5.500"),
          row("2.1", "2", "  Rail", "1.000"),      row("2.2", "1", "  Plate", "3.250"),
          row("2.2.1", "4", "    Bolt", "0.050"), row("3", "1", "Cover", "0.750")};
}

void structuredTests() {
  QVector<int> levels;
  const QVector<QStringList> rows = structured(levels);
  CHECK(order(rows, kComponent, BomOrder::None, {}, levels) == (QVector<int>{0, 1, 2, 3, 4, 5}));
  // Siblings sorted among themselves, each with what it holds under it.
  CHECK(order(rows, kComponent, BomOrder::Ascending, {}, levels) == (QVector<int>{0, 5, 1, 3, 4, 2}));
  CHECK(order(rows, kComponent, BomOrder::Descending, {}, levels) == (QVector<int>{1, 2, 3, 4, 5, 0}));
  CHECK(order(rows, kMass, BomOrder::Ascending, {}, levels) == (QVector<int>{5, 0, 1, 2, 3, 4}));
  CHECK(order(rows, kQuantity, BomOrder::Descending, {}, levels) == (QVector<int>{0, 1, 2, 3, 4, 5}));
  // A match deep down: its parents kept, marked as only there for it.
  const BomShown bolt = presentBomRows(rows, levels, kKinds, -1, BomOrder::None,
                                       filterOn(kComponent, QStringLiteral("bolt")));
  CHECK(bolt.rows == (QVector<int>{1, 3, 4}));
  CHECK(bolt.context == (QVector<bool>{true, true, false}));
  // A parent that matches itself is no context; its children that do not
  // match are left out.
  const BomShown frame = presentBomRows(rows, levels, kKinds, kComponent, BomOrder::Descending,
                                        filterOn(kComponent, QStringLiteral("r*")));
  CHECK(frame.rows == (QVector<int>{1, 2, 5}));
  CHECK(frame.context == (QVector<bool>{false, false, false}));
  // Matches under one parent sorted among themselves, the parent once, a
  // match under a match in its place.
  const BomShown kids = presentBomRows(rows, levels, kKinds, kComponent, BomOrder::Ascending,
                                       filterOn(kComponent, QStringLiteral("L")));
  CHECK(kids.rows == (QVector<int>{1, 3, 4, 2}));
  CHECK(kids.context == (QVector<bool>{true, false, false, false}));
  // An item number's filter matches anywhere in it, as a name's does.
  CHECK(order(rows, -1, BomOrder::None, filterOn(kItem, QStringLiteral("2.?")), levels) ==
        (QVector<int>{1, 2, 3, 4}));
}

void tableTests() {
  ListTable table;
  table.heading = QStringLiteral("Bill of Materials");
  table.columns = QStringList{QStringLiteral("Quantity"), QStringLiteral("Component")};
  table.rows = {{QStringLiteral("1"), QStringLiteral("Base")},
                {QStringLiteral("2"), QStringLiteral("Rail")},
                {QStringLiteral("1"), QStringLiteral("Bracket")}};
  table.tooltips = {QStringLiteral("Base"), QStringLiteral("Rail 1\nRail 2"), QString()};
  table.nameColumn = 1;
  BomShown shown;
  shown.rows = {2, 0};
  shown.context = {false, false};
  const ListTable copied = shownBomTable(table, shown);
  CHECK(copied.heading == table.heading);
  CHECK(copied.columns == table.columns);
  CHECK(copied.nameColumn == 1);
  CHECK(copied.rows == (QVector<QStringList>{{QStringLiteral("1"), QStringLiteral("Bracket")},
                                             {QStringLiteral("1"), QStringLiteral("Base")}}));
  CHECK(copied.tooltips == (QVector<QString>{QString(), QStringLiteral("Base")}));
  // Every row in the list's order when nothing is sorted or filtered.
  const BomShown all = presentBomRows(table.rows, {}, {BomColumnKind::Number, BomColumnKind::Text}, -1,
                                      BomOrder::None, {});
  CHECK(shownBomTable(table, all).rows == table.rows);
  CHECK(shownBomTable(table, all).tooltips == table.tooltips);
}

} // namespace

int bomSortFilterTests() {
  failures = 0;
  stateTests();
  compareTests();
  sortTests();
  filterTests();
  structuredTests();
  tableTests();
  return failures;
}
MITCAD_UNIT_TEST(bomSortFilterTests);
