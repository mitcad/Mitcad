// SPDX-License-Identifier: MIT
// The result rows' one name column and one decimal axis (mitcad#4540): the
// pair's values and two groups (0 mm, -5 mm, 770 mm², 21 mm², 180°,
// 6.843 mm) put their decimal axis (an integer's at its end) at one x and
// their units at one x, a sign left of its digits; a point (x, y, z) at the
// values' left edge; the main value in its larger type on the same axis;
// the axis stays where it is as a group folds; a card too narrow for its
// names and values has every value under its name, never some rows only.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/ResultRows.hpp"

#include <cstdio>
#include <optional>

#include <QApplication>
#include <QLabel>
#include <QLayout>
#include <QString>
#include <QStringList>
#include <QToolButton>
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

QString s(const char* text) { return QString::fromUtf8(text); }

// A row's value label, found by its logged place.
QLabel* valueLabel(const ResultRows& rows, const QString& key) {
  const QString place = QStringLiteral("Panel Test result %1").arg(key);
  for (QLabel* label : rows.findChildren<QLabel*>(QStringLiteral("commandResultValue"))) {
    if (label->property(kResultPlaceProperty).toString() == place) {
      return label;
    }
  }
  return nullptr;
}

Inspection::Value row(const QString& name, const QString& value, bool main = false) {
  Inspection::Value made;
  made.name = name;
  made.value = value;
  made.main = main;
  return made;
}

void settle(ResultRows& rows, int width) {
  rows.resize(width, 600);
  for (int i = 0; i < 4; ++i) {
    if (rows.layout() != nullptr) {
      rows.layout()->activate();
    }
    QApplication::processEvents();
  }
}

// The pair's values and two groups, the ticket's numbers and a point.
Inspection answer() {
  Inspection result;
  result.values = {row(s("Distance"), s("0 mm"), true), row(s("\xce\x94y"), s("-5 mm"))};
  Inspection::Group first;
  first.title = s("Selection 1: planar face");
  first.values = {row(s("Area"), s("770 mm\xc2\xb2")), row(s("Angle"), s("180\xc2\xb0")),
                  row(s("Axis through"), s("(1, 2, 3)"))};
  Inspection::Group second;
  second.title = s("Selection 2: planar face");
  second.values = {row(s("Area"), s("21 mm\xc2\xb2")), row(s("Total boundary length"), s("6.843 mm"))};
  result.groups = {first, second};
  return result;
}

const QStringList kNumbers{s("Distance"), s("\xce\x94y"), s("1 Area"), s("1 Angle"), s("2 Area"),
                           s("2 Total boundary length")};
const QStringList kUnits{s("Distance"), s("\xce\x94y"), s("1 Area"), s("2 Area"), s("2 Total boundary length")};

void axisTests() {
  ResultRows rows(QStringLiteral("Test"));
  rows.set(answer());
  rows.show();
  settle(rows, 1200);

  std::optional<ResultRows::ValuePlace> first = rows.valuePlace(kNumbers.front());
  CHECK(first.has_value());
  if (!first) {
    return;
  }
  // Every number on one axis, every unit on one line after it, the block's
  // left edge one for the pair and both groups.
  for (const QString& key : kNumbers) {
    const std::optional<ResultRows::ValuePlace> place = rows.valuePlace(key);
    CHECK(place.has_value());
    if (!place) {
      continue;
    }
    CHECK(place->axis == first->axis);
    CHECK(place->left == first->left);
    CHECK(place->integer >= place->left);
    CHECK(place->integer < place->axis);
    if (kUnits.contains(key)) {
      CHECK(place->unit == first->unit);
      CHECK(place->unit > place->axis);
    } else {
      CHECK(place->unit == -1); // 180°: the degree sign against the number
    }
  }
  // An integer ends at the axis: the wider starts further left, a sign left
  // of its digits.
  const auto integer = [&rows](const char* key) {
    const std::optional<ResultRows::ValuePlace> place = rows.valuePlace(s(key));
    return place ? place->integer : -1;
  };
  CHECK(integer("1 Area") < integer("2 Area"));                  // 770 before 21
  CHECK(integer("2 Total boundary length") > integer("2 Area")); // 6 after 21
  CHECK(integer("\xce\x94y") < integer("2 Total boundary length")); // -5's sign before 6

  // A point is no number: at the values' left edge.
  const std::optional<ResultRows::ValuePlace> point = rows.valuePlace(s("1 Axis through"));
  CHECK(point.has_value());
  if (point) {
    CHECK(point->left == first->left);
    CHECK(point->axis == -1 && point->unit == -1);
  }
  // Every value stays a label of its whole text.
  QLabel* area = valueLabel(rows, s("1 Area"));
  CHECK(area != nullptr && area->text() == s("770 mm\xc2\xb2"));
  QLabel* distance = valueLabel(rows, s("Distance"));
  CHECK(distance != nullptr && distance->y() == 0);
  CHECK(area != nullptr && area->y() == 0);

  // The logged axis: one x for every number of the pair and both groups.
  const QStringList places = rows.places();
  bool logged = false;
  for (const QString& line : places) {
    if (line.startsWith(QStringLiteral("Panel Test result decimal axis x "))) {
      logged = true;
      const QString xs = line.section(QStringLiteral(" x "), 1, 1).section(QLatin1Char(','), 0, 0);
      CHECK(!xs.contains(QLatin1Char(' ')));
      for (const QString& key : kNumbers) {
        CHECK(line.contains(key));
      }
    }
  }
  CHECK(logged);
  CHECK(places.last().endsWith(QStringLiteral("one line each")));

  // A folded group keeps the axis where it was.
  QToolButton* header = rows.findChild<QToolButton*>(QStringLiteral("commandResultGroup2"));
  CHECK(header != nullptr);
  if (header != nullptr) {
    header->click();
    settle(rows, 1200);
    CHECK(!rows.valuePlace(s("2 Area")).has_value()); // out of sight
    const std::optional<ResultRows::ValuePlace> folded = rows.valuePlace(s("1 Area"));
    CHECK(folded.has_value() && folded->axis == first->axis && folded->unit == first->unit);
    header->click();
    settle(rows, 1200);
  }

  // Too narrow for the names and the block: every value under its name.
  settle(rows, 120);
  for (const QString& key : kNumbers) {
    CHECK(!rows.valuePlace(key).has_value());
    QLabel* label = valueLabel(rows, key);
    CHECK(label != nullptr && label->y() > 0);
  }
  QLabel* pointLabel = valueLabel(rows, s("1 Axis through"));
  CHECK(pointLabel != nullptr && pointLabel->y() > 0);
  const QStringList narrow = rows.places();
  CHECK(narrow.last().contains(QStringLiteral("under their names: Distance, ")));
  CHECK(!narrow.join(QLatin1Char('\n')).contains(QStringLiteral("decimal axis")));

  // Wide again: one line each, on the axis as before.
  settle(rows, 1200);
  const std::optional<ResultRows::ValuePlace> again = rows.valuePlace(s("2 Total boundary length"));
  CHECK(again.has_value() && again->axis == first->axis);
}

} // namespace

int resultRowsColumnTests() {
  failures = 0;
  axisTests();
  return failures;
}

MITCAD_UNIT_TEST(resultRowsColumnTests);
