// SPDX-License-Identifier: MIT
// The result rows' name column (mitcad#3723): a group's names share one
// column, as wide as its widest name where every value fits beside it; where
// a long name would put another row's long value under its name, the column
// narrows to the widest name that keeps every row on one line and the long
// name's value follows it on its own line; where no column keeps a row on
// one line, the column is the widest name again and only that row's value
// goes under its name.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/ResultRows.hpp"

#include <cstdio>

#include <QApplication>
#include <QLabel>
#include <QLayout>
#include <QString>
#include <QVariant>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "result_rows_column.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

constexpr int kGap = 12; // ValueLine's gap between a name and its value

// A row's labels as the rows show them: its value found by its logged place.
struct Shown {
  QLabel* name = nullptr;
  QLabel* value = nullptr;
};

Shown shownRow(const ResultRows& rows, const QString& key) {
  Shown shown;
  const QString place = QStringLiteral("Panel Test result %1").arg(key);
  for (QLabel* label : rows.findChildren<QLabel*>(QStringLiteral("commandResultValue"))) {
    if (label->property(kResultPlaceProperty).toString() == place) {
      shown.value = label;
    }
  }
  if (shown.value == nullptr || shown.value->parentWidget() == nullptr) {
    return shown;
  }
  for (QLabel* label : shown.value->parentWidget()->findChildren<QLabel*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (label != shown.value) {
      shown.name = label;
    }
  }
  return shown;
}

// A label's one-line width as the rows' labels have it.
int textWidth(const QString& text) {
  QLabel label(text);
  label.setTextFormat(Qt::PlainText);
  label.setWordWrap(false);
  return label.sizeHint().width();
}

Inspection::Value row(const QString& name, const QString& value) {
  Inspection::Value made;
  made.name = name;
  made.value = value;
  return made;
}

void settle(ResultRows& rows, int width) {
  rows.resize(width, 400);
  for (int i = 0; i < 4; ++i) {
    if (rows.layout() != nullptr) {
      rows.layout()->activate();
    }
    QApplication::processEvents();
  }
}

// The rows laid out with their lines `lineWidth` wide; the line's width as
// it is then.
int layOut(ResultRows& rows, int lineWidth, const Shown& any) {
  if (any.value == nullptr || any.value->parentWidget() == nullptr) {
    return -1;
  }
  const QWidget* line = any.value->parentWidget();
  // The rows' margins and the group's indent around its lines, as laid out.
  settle(rows, lineWidth + 100);
  settle(rows, lineWidth + (rows.width() - line->width()));
  return line->width();
}

bool oneLine(const Shown& shown) { return shown.value != nullptr && shown.value->y() == 0; }

void columnTests() {
  const QString shortName = QStringLiteral("Area");
  const QString middleName = QStringLiteral("Diameter");
  const QString longName = QStringLiteral("Total boundary length");
  const QString shortValue = QStringLiteral("1 mm");
  // A value long enough that the middle name and it are wider than the
  // long name and a short value, with room to spare.
  QString longValue = QStringLiteral("1.5 mm²");
  const int middle = textWidth(middleName);
  const int longest = textWidth(longName);
  while (middle + textWidth(longValue) < longest + textWidth(shortValue) + 8) {
    longValue.prepend(QLatin1Char('9'));
  }
  CHECK(textWidth(shortName) < middle);
  CHECK(middle + 2 < longest);

  ResultRows rows(QStringLiteral("Test"));
  Inspection result;
  Inspection::Group group;
  group.title = QStringLiteral("Selection 1: cylindrical face");
  group.values = {row(middleName, shortValue), row(shortName, longValue), row(longName, shortValue)};
  result.groups.push_back(group);
  rows.set(result);
  rows.show();
  const Shown diameter = shownRow(rows, QStringLiteral("1 Diameter"));
  const Shown area = shownRow(rows, QStringLiteral("1 Area"));
  const Shown total = shownRow(rows, QStringLiteral("1 Total boundary length"));
  CHECK(diameter.name != nullptr && diameter.value != nullptr);
  CHECK(area.name != nullptr && area.value != nullptr);
  CHECK(total.name != nullptr && total.value != nullptr);
  if (diameter.value == nullptr || area.value == nullptr || total.value == nullptr || diameter.name == nullptr ||
      area.name == nullptr || total.name == nullptr) {
    return;
  }
  const int middleShown = diameter.name->sizeHint().width();
  const int longestShown = total.name->sizeHint().width();
  const int wideShown = area.value->sizeHint().width();

  // Room for every value beside the widest name: one column of it.
  int width = layOut(rows, longestShown + kGap + wideShown + 20, area);
  CHECK(width >= longestShown + kGap + wideShown);
  CHECK(oneLine(diameter) && oneLine(area) && oneLine(total));
  CHECK(diameter.value->x() == longestShown + kGap);
  CHECK(area.value->x() == longestShown + kGap);
  CHECK(total.value->x() == longestShown + kGap);

  // The long value fits beside the middle name but not beside the long
  // one (mitcad#3723: the Area under its name): the column is the middle
  // name's, the long name's value after it on its line.
  width = layOut(rows, middleShown + kGap + wideShown + 2, area);
  CHECK(width >= middleShown + kGap + wideShown);
  CHECK(width < longestShown + kGap + wideShown);
  CHECK(width >= longestShown + kGap + total.value->sizeHint().width());
  CHECK(oneLine(diameter) && oneLine(area) && oneLine(total));
  CHECK(diameter.value->x() == middleShown + kGap);
  CHECK(area.value->x() == middleShown + kGap);
  CHECK(total.value->x() == longestShown + kGap);
  CHECK(area.value->x() + wideShown <= width);

  // Too narrow for the long value beside any name: it goes under its name,
  // the others stay in the widest name's column.
  const int shortShown = area.name->sizeHint().width();
  width = layOut(rows, shortShown + kGap + wideShown - 10, area);
  CHECK(width < shortShown + kGap + wideShown);
  CHECK(!oneLine(area));
  CHECK(area.value->y() > 0);
  if (width >= longestShown + kGap + total.value->sizeHint().width()) {
    CHECK(oneLine(diameter) && oneLine(total));
    CHECK(diameter.value->x() == longestShown + kGap);
    CHECK(total.value->x() == longestShown + kGap);
  }
}

} // namespace

int resultRowsColumnTests() {
  failures = 0;
  columnTests();
  return failures;
}

MITCAD_UNIT_TEST(resultRowsColumnTests);
