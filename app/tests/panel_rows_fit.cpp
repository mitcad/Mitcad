// SPDX-License-Identifier: MIT
// Rows of a command panel narrower than what they hold (mitcad#7196): a
// list's columns all inside it, the widest elided with its text as its
// tooltip (framework/FittedColumns.hpp), and a note's buttons in lines that
// wrap (framework/NoteRow.hpp). On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/FittedColumns.hpp"
#include "framework/NoteRow.hpp"

#include <QAbstractItemModel>
#include <QCoreApplication>
#include <QEvent>
#include <QEventLoop>
#include <QFormLayout>
#include <QHeaderView>
#include <QPoint>
#include <QPushButton>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QTreeWidgetItem>
#include <QWidget>

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

#define CHECK(condition)                                                                                               \
  do {                                                                                                                 \
    if (!(condition)) {                                                                                                \
      std::fprintf(stderr, "panel_rows_fit.cpp:%d: %s\n", __LINE__, #condition);                                       \
      ++failures;                                                                                                      \
    }                                                                                                                  \
  } while (false)

// Lets the posted layouts run.
void settle() {
  for (int pass = 0; pass < 5; ++pass) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents);
  }
}

void widthTests() {
  using mitcad::fittedColumnWidths;
  using Widths = std::vector<int>;
  // Room for all: the widest takes the rest, the first of equals.
  CHECK(fittedColumnWidths({40, 60, 50, 70}, 300) == Widths({40, 60, 50, 150}));
  CHECK(fittedColumnWidths({50, 50}, 120) == Widths({70, 50}));
  CHECK(fittedColumnWidths({10, 20}, 30) == Widths({10, 20}));
  // The text column takes it where the definition names one.
  CHECK(fittedColumnWidths({40, 60, 50, 70}, 300, 1) == Widths({40, 140, 50, 70}));
  CHECK(fittedColumnWidths({20, 200, 60, 70}, 230, 2) == Widths({20, 80, 60, 70}));
  // Too little: the widest gives way alone, then the widest two alike.
  CHECK(fittedColumnWidths({20, 200, 60, 70}, 230) == Widths({20, 80, 60, 70}));
  CHECK(fittedColumnWidths({20, 200, 180, 30}, 201) == Widths({20, 76, 75, 30}));
  CHECK(fittedColumnWidths({10, 20}, 0) == Widths({0, 0}));
  CHECK(fittedColumnWidths({}, 100).empty());
}

int shownWidth(const mitcad::FittedColumnsTable& table) {
  int width = 0;
  for (int column = 0; column < table.columnCount(); ++column) {
    width += table.isColumnHidden(column) ? 0 : table.columnWidth(column);
  }
  return width;
}

void tableTests() {
  const QString name = QStringLiteral("The outer panel before the winglet of the left wing");
  mitcad::FittedColumnsTable table;
  table.setRootIsDecorated(false);
  table.setColumnCount(4);
  table.setHeaderLabels(
      {QStringLiteral("Mark"), QStringLiteral("Panel"), QStringLiteral("Span"), QStringLiteral("Chord")});
  auto* item =
      new QTreeWidgetItem({QStringLiteral("1"), name, QStringLiteral("200 mm"), QStringLiteral("150 mm")});
  table.addTopLevelItem(item);
  int others = 0; // what the short columns need
  for (const int column : {0, 2, 3}) {
    others += std::max(table.header()->sectionSizeHint(column),
                       table.sizeHintForIndex(table.model()->index(0, column)).width());
  }
  const int nameWidth = table.sizeHintForIndex(table.model()->index(0, 1)).width();
  table.resize(others + nameWidth / 2, 200);
  table.show();
  settle();
  // Narrow: every column inside, the name elided and told, the others whole.
  CHECK(shownWidth(table) == table.viewport()->width() && table.columnsPastEdge() == 0);
  CHECK(table.columnWidth(1) < nameWidth && item->toolTip(1) == name);
  for (const int column : {0, 2, 3}) {
    CHECK(table.columnWidth(column) >= table.header()->sectionSizeHint(column));
    CHECK(item->toolTip(column).isEmpty() && table.headerItem()->toolTip(column).isEmpty());
  }
  // Wide: the name has the room, no tooltip.
  table.resize(others + 2 * nameWidth, 200);
  settle();
  CHECK(shownWidth(table) == table.viewport()->width() && table.columnWidth(1) > nameWidth);
  CHECK(item->toolTip(1).isEmpty());
  // A short name's column has it all the same, once it is the named one.
  const int spanWidth = table.columnWidth(2);
  item->setText(1, QStringLiteral("In"));
  item->setText(3, QStringLiteral("As the station before"));
  table.setTextColumn(1);
  table.fitColumns();
  CHECK(shownWidth(table) == table.viewport()->width() && table.columnWidth(1) > table.columnWidth(3));
  CHECK(table.columnWidth(2) == spanWidth);
  // A column left out gives its width to the others.
  table.setColumnHidden(2, true);
  table.fitColumns();
  CHECK(shownWidth(table) == table.viewport()->width() && table.columnsPastEdge() == 0);
}

// The text buttons' boxes in the row.
std::vector<QRect> buttonBoxes(const mitcad::NoteRow& row) {
  std::vector<QRect> boxes;
  for (const QPushButton* button : row.buttons()) {
    boxes.emplace_back(button->mapTo(&row, QPoint(0, 0)), button->size());
  }
  return boxes;
}

void sizeRow(mitcad::NoteRow& row, int width) {
  row.resize(width, row.heightForWidth(width));
  settle();
}

void buttonTests() {
  mitcad::NoteRow row;
  row.setNote(QStringLiteral("Middle, 2 of 3"),
              {QStringLiteral("Add Section"), QStringLiteral("Add Section Before"), QStringLiteral("Split")}, {}, true);
  row.show();
  settle();
  const int line = row.sizeHint().width();
  sizeRow(row, line);
  const std::vector<QRect> beside = buttonBoxes(row);
  CHECK(beside.size() == 3);
  if (beside.size() != 3) {
    return;
  }
  // They fit: in one line, 6 px apart, the last ending at the row's end.
  CHECK(beside[0].top() == beside[1].top() && beside[1].top() == beside[2].top());
  CHECK(beside[1].left() == beside[0].left() + beside[0].width() + 6);
  CHECK(beside[2].left() + beside[2].width() == line);
  const int low = row.height();
  // One pixel less: the last in a line of its own, each as wide as before.
  sizeRow(row, line - 1);
  const std::vector<QRect> wrapped = buttonBoxes(row);
  CHECK(wrapped[0].top() == wrapped[1].top() && wrapped[2].top() == wrapped[0].top() + wrapped[0].height() + 6);
  CHECK(wrapped[2].left() == wrapped[0].left() && row.height() > low);
  for (std::size_t i = 0; i < wrapped.size(); ++i) {
    CHECK(wrapped[i].size() == beside[i].size() && row.rect().contains(wrapped[i]));
    for (std::size_t other = 0; other < i; ++other) {
      CHECK(!wrapped[i].intersects(wrapped[other]));
    }
  }
  // Across the panel its least width is a button's; beside a label the
  // whole line with the form's spacing, until the labels stand above.
  CHECK(row.minimumSizeHint().width() < line);
  QWidget host;
  auto* form = new QFormLayout(&host);
  form->setHorizontalSpacing(10);
  form->setRowWrapPolicy(QFormLayout::WrapLongRows);
  row.setBesideLabelIn(form);
  CHECK(row.minimumSizeHint().width() == line + 10);
  form->setRowWrapPolicy(QFormLayout::WrapAllRows);
  CHECK(row.minimumSizeHint().width() < line);
}

} // namespace

int panelRowsFitTests() {
  failures = 0;
  widthTests();
  tableTests();
  buttonTests();
  return failures;
}
MITCAD_UNIT_TEST(panelRowsFitTests);
