// SPDX-License-Identifier: MIT
// A sketch's curve rows taken out of the Browser in one step
// (browser/DeleteRows.hpp, mitcad#6402), counted by what the tree tells its
// view: once for all of a dense sketch's rows, not once a row. Rows that are
// not named stay in their order.
#include "UnitTests.hpp"
#include "browser/DeleteRows.hpp"

#include <cstdio>

#include <QAbstractItemModel>
#include <QList>
#include <QModelIndex>
#include <QObject>
#include <QString>
#include <QTreeWidget>
#include <QTreeWidgetItem>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "delete_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr int kCurves = 14084;

QTreeWidgetItem* sketchRow(QTreeWidget& tree, int curves) {
  auto* sketch = new QTreeWidgetItem(&tree);
  QList<QTreeWidgetItem*> rows;
  for (int curve = 0; curve < curves; ++curve) {
    auto* row = new QTreeWidgetItem();
    row->setText(0, QString::number(curve));
    rows.append(row);
  }
  sketch->addChildren(rows);
  return sketch;
}

void allRowsInOneStep() {
  QTreeWidget tree;
  QTreeWidgetItem* sketch = sketchRow(tree, kCurves);
  int told = 0;
  int taken = 0;
  QObject::connect(tree.model(), &QAbstractItemModel::rowsRemoved, &tree,
                   [&told, &taken](const QModelIndex&, int first, int last) {
                     ++told;
                     taken += last - first + 1;
                   });
  int asked = 0;
  const int deleted = mitcad::deleteRows(sketch, [&asked](QTreeWidgetItem*) {
    ++asked;
    return true;
  });
  CHECK(deleted == kCurves);
  CHECK(asked == kCurves);
  CHECK(told == 1);
  CHECK(taken == kCurves);
  CHECK(sketch->childCount() == 0);
  CHECK(tree.topLevelItemCount() == 1);
  // None left: the view is told nothing.
  CHECK(mitcad::deleteRows(sketch, [](QTreeWidgetItem*) { return true; }) == 0);
  CHECK(told == 1);
}

void otherRowsStay() {
  QTreeWidget tree;
  QTreeWidgetItem* sketch = sketchRow(tree, 6);
  const int deleted =
      mitcad::deleteRows(sketch, [](const QTreeWidgetItem* row) { return row->text(0).toInt() % 2 == 1; });
  CHECK(deleted == 3);
  CHECK(sketch->childCount() == 3);
  for (int at = 0; at < sketch->childCount(); ++at) {
    CHECK(sketch->child(at)->text(0) == QString::number(2 * at));
  }
}

} // namespace

int deleteRowsTests() {
  failures = 0;
  allRowsInOneStep();
  otherRowsStay();
  return failures;
}

MITCAD_UNIT_TEST(deleteRowsTests);
