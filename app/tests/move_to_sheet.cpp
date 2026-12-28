// SPDX-License-Identifier: MIT
// The menu entry that moves drawing views to another sheet
// (drawings/MoveToSheet, mitcad#6961): a plain entry naming the sheet when
// the drawing has one other sheet, the submenu Move to Sheet when it has
// several, nothing when it has none (mitcad#7262: a submenu of one entry in
// a drawing of two sheets).
#include "UnitTests.hpp"
#include "drawings/MoveToSheet.hpp"

#include <cstdio>

#include <QAction>
#include <QList>
#include <QMenu>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "move_to_sheet.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The menu made for views on the sheets `on`, and what choosing did.
struct Made {
  Made(const QStringList& sheets, const QList<int>& on) {
    text = mitcad::drawings::addMoveToSheet(menu, sheets, on, [this](int sheet) { moved << sheet; });
  }
  QMenu menu;
  QString text;
  QList<int> moved;
};

void noOtherSheet() {
  const Made one({QStringLiteral("Sheet1")}, {0});
  CHECK(one.text.isEmpty());
  CHECK(one.menu.actions().isEmpty());
}

void oneOtherSheet() {
  Made made({QStringLiteral("Sheet1"), QStringLiteral("Sheet2")}, {0, 0});
  CHECK(made.text == QStringLiteral("Move to Sheet2"));
  CHECK(made.menu.actions().size() == 1);
  if (made.menu.actions().size() == 1) {
    QAction* entry = made.menu.actions().constFirst();
    CHECK(entry->menu() == nullptr);
    CHECK(entry->text() == QStringLiteral("Move to Sheet2"));
    entry->trigger();
  }
  CHECK(made.moved == QList<int>{1});
  // A name's own & is shown, no key of the menu's.
  const Made named({QStringLiteral("Cuts & Bends"), QStringLiteral("Sheet2")}, {1});
  CHECK(named.text == QStringLiteral("Move to Cuts & Bends"));
  CHECK(named.menu.actions().size() == 1 &&
        named.menu.actions().constFirst()->text() == QStringLiteral("Move to Cuts && Bends"));
}

// The submenu of `made`, its entries as `names`, the last one chosen.
void submenuOf(Made& made, const QStringList& names, int last) {
  CHECK(made.text == QStringLiteral("Move to Sheet"));
  CHECK(made.menu.actions().size() == 1);
  const QMenu* submenu = made.menu.actions().isEmpty() ? nullptr : made.menu.actions().constFirst()->menu();
  CHECK(submenu != nullptr);
  if (submenu == nullptr) {
    return;
  }
  QStringList shown;
  for (const QAction* entry : submenu->actions()) {
    shown << entry->text();
  }
  CHECK(shown == names);
  if (!submenu->actions().isEmpty()) {
    submenu->actions().constLast()->trigger();
  }
  CHECK(made.moved == QList<int>{last});
}

void severalOtherSheets() {
  Made three({QStringLiteral("Sheet1"), QStringLiteral("Sheet2"), QStringLiteral("Sheet3")}, {1});
  submenuOf(three, {QStringLiteral("Sheet1"), QStringLiteral("Sheet3")}, 2);
  // Views on both sheets of a drawing: either sheet takes the others.
  Made both({QStringLiteral("Sheet1"), QStringLiteral("Sheet2")}, {0, 1});
  submenuOf(both, {QStringLiteral("Sheet1"), QStringLiteral("Sheet2")}, 1);
}

} // namespace

int moveToSheetTests() {
  failures = 0;
  noOtherSheet();
  oneOtherSheet();
  severalOtherSheets();
  return failures;
}
MITCAD_UNIT_TEST(moveToSheetTests);
