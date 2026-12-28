// SPDX-License-Identifier: MIT
// Several rows of the Property Sets window's table (mitcad#7004,
// browser/PropertyTable.hpp), shown on the offscreen platform and driven by
// the events the window gets:
//   1. Ctrl+click adds and takes out a row, Shift+click selects a range;
//   2. a double-click on one of three selected rows calls the editor with
//      all three selected, also after its release; a click selects the row
//      alone;
//   3. Delete (Backspace too on macOS) calls the removal once, not with a
//      modifier;
//   4. typing a row's name selects that row alone, and Shift+Down goes on from it;
//   5. a click counts as one on its row only without Ctrl and Shift.
#include "UnitTests.hpp"

#include <cstdio>

#include <QApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QList>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QTreeWidgetItem>
#include <QWidget>

#include "browser/PropertyTable.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "property_table_rows.cpp:%d: check failed: %s (%s)\n", line, expression, qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

QString selectedRows(const mitcad::PropertyTable& table) {
  QStringList names;
  const QList<QTreeWidgetItem*> items = table.selectedItems();
  for (const QTreeWidgetItem* item : items) {
    names << item->text(0);
  }
  names.sort();
  return names.join(QLatin1Char(' '));
}

void mouse(mitcad::PropertyTable& table, QEvent::Type type, const QTreeWidgetItem* item, Qt::KeyboardModifiers modifiers) {
  const QPointF at(table.visualItemRect(item).center());
  const QPointF global(table.viewport()->mapToGlobal(at.toPoint()));
  const Qt::MouseButtons held = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
  QMouseEvent event(type, at, global, Qt::LeftButton, held, modifiers);
  QApplication::sendEvent(table.viewport(), &event);
}

void key(QWidget& target, int code, Qt::KeyboardModifiers modifiers = Qt::NoModifier, const QString& text = {}) {
  QKeyEvent press(QEvent::KeyPress, code, modifiers, text);
  QApplication::sendEvent(&target, &press);
}

// The modifier keys held from here on, none: let go. The view asks the
// application for them (QGuiApplication::keyboardModifiers) to keep the row
// where Shift+click's range starts; a sent mouse event does not set them, a
// sent key press does. QKeyEvent::modifiers() turns Shift over for the Shift
// key's own event (the state after it), so the event is made with the
// opposite of what it is to say.
void hold(QWidget& target, Qt::KeyboardModifiers modifiers) {
  key(target, Qt::Key_Shift, modifiers ^ Qt::ShiftModifier);
  const Qt::KeyboardModifiers held = QGuiApplication::keyboardModifiers();
  CHECK(held == modifiers, QStringLiteral("held 0x%1, asked 0x%2").arg(held.toInt(), 0, 16).arg(modifiers.toInt(), 0, 16));
}

void click(mitcad::PropertyTable& table, const QTreeWidgetItem* item, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  hold(table, modifiers);
  mouse(table, QEvent::MouseButtonPress, item, modifiers);
  mouse(table, QEvent::MouseButtonRelease, item, modifiers);
  hold(table, Qt::NoModifier);
}

} // namespace

int propertyTableRowsTests() {
  failures = 0;
  QString edited; // the rows selected as the editor was called
  int removals = 0;
  mitcad::PropertyTable* view = nullptr;
  mitcad::PropertyTable table([&view, &edited](QTreeWidgetItem*, int) { edited = selectedRows(*view); },
                              [&removals] { ++removals; });
  view = &table;
  table.setColumnCount(4);
  table.setEditTriggers(QAbstractItemView::NoEditTriggers);
  table.resize(480, 320);
  auto* set = new QTreeWidgetItem(&table, {QStringLiteral("Identity")});
  QList<QTreeWidgetItem*> rows;
  for (const QString& name : {QStringLiteral("Alpha"), QStringLiteral("Bravo"), QStringLiteral("Charlie"),
                              QStringLiteral("Delta")}) {
    rows << new QTreeWidgetItem(set, {name, QStringLiteral("1")});
  }
  set->setExpanded(true);
  QObject::connect(&table, &QTreeWidget::itemDoubleClicked, &table,
                   [&table, &edited](QTreeWidgetItem*, int) { edited = selectedRows(table); });
  table.show();
  QApplication::processEvents();

  // 1. Ctrl+click and Shift+click.
  click(table, rows.at(0));
  click(table, rows.at(2), Qt::ControlModifier);
  CHECK(selectedRows(table) == QStringLiteral("Alpha Charlie"), selectedRows(table));
  click(table, rows.at(2), Qt::ControlModifier);
  CHECK(selectedRows(table) == QStringLiteral("Alpha"), selectedRows(table));
  click(table, rows.at(0));
  click(table, rows.at(2), Qt::ShiftModifier);
  CHECK(selectedRows(table) == QStringLiteral("Alpha Bravo Charlie"), selectedRows(table));

  // 2. The double-click: press, release, double-click, release.
  click(table, rows.at(1));
  CHECK(selectedRows(table) == QStringLiteral("Bravo"), selectedRows(table));
  mouse(table, QEvent::MouseButtonDblClick, rows.at(1), Qt::NoModifier);
  CHECK(edited == QStringLiteral("Alpha Bravo Charlie"), edited);
  mouse(table, QEvent::MouseButtonRelease, rows.at(1), Qt::NoModifier);
  CHECK(selectedRows(table) == QStringLiteral("Alpha Bravo Charlie"), selectedRows(table));
  // F2 edits the same rows.
  edited.clear();
  key(table, Qt::Key_F2);
  CHECK(edited == QStringLiteral("Alpha Bravo Charlie"), edited);
  // A double-click on a row that is not one of them is that row's.
  click(table, rows.at(3));
  mouse(table, QEvent::MouseButtonDblClick, rows.at(3), Qt::NoModifier);
  CHECK(edited == QStringLiteral("Delta"), edited);
  mouse(table, QEvent::MouseButtonRelease, rows.at(3), Qt::NoModifier);
  CHECK(selectedRows(table) == QStringLiteral("Delta"), selectedRows(table));

  // 3. The Delete key.
  key(table, Qt::Key_Delete);
  CHECK(removals == 1, QString::number(removals));
  key(table, Qt::Key_Delete, Qt::ShiftModifier);
  CHECK(removals == 1, QString::number(removals));
  key(table, Qt::Key_Backspace);
#ifdef Q_OS_MACOS
  CHECK(removals == 2, QString::number(removals));
#else
  CHECK(removals == 1, QString::number(removals));
#endif

  // 4. Typing a name.
  table.selectAll();
  key(table, Qt::Key_B, Qt::NoModifier, QStringLiteral("b"));
  CHECK(selectedRows(table) == QStringLiteral("Bravo"), selectedRows(table));
  // Shift+Down goes on from it.
  key(table, Qt::Key_Down, Qt::ShiftModifier);
  CHECK(selectedRows(table) == QStringLiteral("Bravo Charlie"), selectedRows(table));
  hold(table, Qt::NoModifier); // not left held for the tests after this one

  // 5. What is a click on a row.
  mouse(table, QEvent::MouseButtonPress, rows.at(0), Qt::NoModifier);
  const QPointF at(table.visualItemRect(rows.at(0)).center());
  const QPointF global(table.viewport()->mapToGlobal(at.toPoint()));
  const QMouseEvent plain(QEvent::MouseButtonRelease, at, global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  const QMouseEvent adding(QEvent::MouseButtonRelease, at, global, Qt::LeftButton, Qt::NoButton, Qt::ControlModifier);
  CHECK(table.clickedOn(&plain, table.indexOf(rows.at(0), 1)), QStringLiteral("plain click"));
  CHECK(!table.clickedOn(&plain, table.indexOf(rows.at(1), 1)), QStringLiteral("a drag to another row"));
  CHECK(!table.clickedOn(&adding, table.indexOf(rows.at(0), 1)), QStringLiteral("Ctrl+click"));
  mouse(table, QEvent::MouseButtonRelease, rows.at(0), Qt::NoModifier);

  if (failures == 0) {
    std::printf("property table rows: ok\n");
  }
  return failures == 0 ? 0 : 1;
}

MITCAD_UNIT_TEST(propertyTableRowsTests);
