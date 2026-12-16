// SPDX-License-Identifier: MIT
// The project picker's rows in Design mode (mitcad#5090, projects/
// PickerRows.hpp): a list as the picker builds it (a project, a folder in
// it, designs above, in and below the folder), clicked with the mouse on
// the offscreen platform. Several designs: a click chooses one, Shift+click
// adds the designs between (not the folder row between them), Ctrl+click
// adds and takes out one, a click on the folder or the project chooses
// none; the files come in the list's order. One design (the other modes,
// and the picker without `multiple`): Ctrl+click still chooses only the
// design clicked.
#include "UnitTests.hpp"
#include "projects/PickerRows.hpp"

#include <cstdio>

#include <QApplication>
#include <QCoreApplication>
#include <QMouseEvent>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "picker_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kRoot = QStringLiteral("/work/Shop");

QTreeWidgetItem* addRow(QTreeWidget* tree, QTreeWidgetItem* parent, int type, const QString& path, bool multiple) {
  auto* item = parent != nullptr ? new QTreeWidgetItem(parent) : new QTreeWidgetItem(tree);
  item->setText(0, path.isEmpty() ? QStringLiteral("Shop") : path.section(QLatin1Char('/'), -1));
  item->setData(0, picker::kTypeRole, type);
  item->setData(0, picker::kRootRole, kRoot);
  item->setData(0, picker::kPathRole, path);
  item->setData(0, picker::kKeyRole, path.isEmpty() ? QStringLiteral("Shop") : QStringLiteral("Shop/") + path);
  item->setFlags(picker::rowFlags(type, multiple));
  return item;
}

// A press and release on the row, with the modifiers held.
void click(QTreeWidget* tree, QTreeWidgetItem* item, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  QCoreApplication::processEvents();
  QWidget* viewport = tree->viewport();
  const QPoint at = tree->visualItemRect(item).center();
  for (const QEvent::Type type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
    const Qt::MouseButtons held = type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton;
    QMouseEvent event(type, QPointF(at), QPointF(viewport->mapToGlobal(at)), Qt::LeftButton, held, modifiers);
    QCoreApplication::sendEvent(viewport, &event);
  }
  QCoreApplication::processEvents();
}

QStringList chosen(QTreeWidget* tree, bool multiple) {
  return picker::designFilesOf(picker::chosenDesigns(tree, multiple));
}

QString file(const QString& path) { return kRoot + QLatin1Char('/') + path; }

// The list: Shop > plate, parts/ > (bolt, nut), washer.
struct List {
  QTreeWidget tree;
  QTreeWidgetItem* project = nullptr;
  QTreeWidgetItem* plate = nullptr;
  QTreeWidgetItem* parts = nullptr;
  QTreeWidgetItem* bolt = nullptr;
  QTreeWidgetItem* nut = nullptr;
  QTreeWidgetItem* washer = nullptr;

  explicit List(bool multiple) {
    tree.setHeaderHidden(true);
    tree.setColumnCount(1);
    picker::setRowSelection(&tree, multiple);
    project = addRow(&tree, nullptr, picker::kProjectRow, QString(), multiple);
    plate = addRow(&tree, project, picker::kDesignRow, QStringLiteral("plate.mitcad"), multiple);
    parts = addRow(&tree, project, picker::kFolderRow, QStringLiteral("parts"), multiple);
    bolt = addRow(&tree, parts, picker::kDesignRow, QStringLiteral("parts/bolt.mitcad"), multiple);
    nut = addRow(&tree, parts, picker::kDesignRow, QStringLiteral("parts/nut.mitcad"), multiple);
    washer = addRow(&tree, project, picker::kDesignRow, QStringLiteral("washer.mitcad"), multiple);
    tree.expandAll();
    tree.resize(320, 320);
    tree.show();
    QCoreApplication::processEvents();
  }
};

void flagTests() {
  // Several designs: only the design rows are selectable.
  CHECK(picker::rowFlags(picker::kDesignRow, true) == (Qt::ItemIsEnabled | Qt::ItemIsSelectable));
  CHECK(picker::rowFlags(picker::kProjectRow, true) == Qt::ItemIsEnabled);
  CHECK(picker::rowFlags(picker::kFolderRow, true) == Qt::ItemIsEnabled);
  // One row: every row selectable, as before.
  for (const int type : {picker::kProjectRow, picker::kFolderRow, picker::kDesignRow}) {
    CHECK(picker::rowFlags(type, false) == (Qt::ItemIsEnabled | Qt::ItemIsSelectable));
  }
  CHECK(picker::designFileOf(nullptr).isEmpty());
}

void severalTests() {
  List list(true);
  QTreeWidget* tree = &list.tree;
  CHECK(tree->selectionMode() == QAbstractItemView::ExtendedSelection);
  CHECK(chosen(tree, true).isEmpty());

  // A click: that design.
  click(tree, list.plate);
  CHECK(chosen(tree, true) == QStringList{file(QStringLiteral("plate.mitcad"))});

  // Shift+click: the designs from plate to nut, over the folder row parts,
  // which is not chosen.
  click(tree, list.nut, Qt::ShiftModifier);
  CHECK(chosen(tree, true) == (QStringList{file(QStringLiteral("plate.mitcad")), file(QStringLiteral("parts/bolt.mitcad")),
                                           file(QStringLiteral("parts/nut.mitcad"))}));
  CHECK(!list.parts->isSelected());
  CHECK(!list.project->isSelected());

  // Ctrl+click adds washer, then takes bolt out; the list's order kept.
  click(tree, list.washer, Qt::ControlModifier);
  CHECK(chosen(tree, true) == (QStringList{file(QStringLiteral("plate.mitcad")), file(QStringLiteral("parts/bolt.mitcad")),
                                           file(QStringLiteral("parts/nut.mitcad")), file(QStringLiteral("washer.mitcad"))}));
  click(tree, list.bolt, Qt::ControlModifier);
  CHECK(chosen(tree, true) == (QStringList{file(QStringLiteral("plate.mitcad")), file(QStringLiteral("parts/nut.mitcad")),
                                           file(QStringLiteral("washer.mitcad"))}));

  // Ctrl+click on the folder: it is current, the designs stay chosen.
  click(tree, list.parts, Qt::ControlModifier);
  CHECK(tree->currentItem() == list.parts);
  CHECK(!list.parts->isSelected());
  CHECK(chosen(tree, true).size() == 3);

  // A plain click on the folder or the project: nothing chosen (Insert
  // waits for a design).
  click(tree, list.parts);
  CHECK(tree->currentItem() == list.parts);
  CHECK(chosen(tree, true).isEmpty());
  click(tree, list.washer);
  click(tree, list.project);
  CHECK(chosen(tree, true).isEmpty());

  // Shift+click from a design upwards, over the folder: every design, in
  // the list's order.
  click(tree, list.washer);
  click(tree, list.plate, Qt::ShiftModifier);
  CHECK(chosen(tree, true) == (QStringList{file(QStringLiteral("plate.mitcad")), file(QStringLiteral("parts/bolt.mitcad")),
                                           file(QStringLiteral("parts/nut.mitcad")), file(QStringLiteral("washer.mitcad"))}));
  CHECK(!list.parts->isSelected());
}

void singleTests() {
  List list(false);
  QTreeWidget* tree = &list.tree;
  CHECK(tree->selectionMode() == QAbstractItemView::SingleSelection);
  click(tree, list.plate);
  CHECK(chosen(tree, false) == QStringList{file(QStringLiteral("plate.mitcad"))});
  // Ctrl+click and Shift+click choose the design clicked alone.
  click(tree, list.washer, Qt::ControlModifier);
  CHECK(chosen(tree, false) == QStringList{file(QStringLiteral("washer.mitcad"))});
  click(tree, list.bolt, Qt::ShiftModifier);
  CHECK(chosen(tree, false) == QStringList{file(QStringLiteral("parts/bolt.mitcad"))});
  CHECK(tree->selectedItems().size() == 1);
  // The folder is selectable there, and no design.
  click(tree, list.parts);
  CHECK(list.parts->isSelected());
  CHECK(chosen(tree, false).isEmpty());
}

} // namespace

int pickerRowsTests() {
  failures = 0;
  flagTests();
  severalTests();
  singleTests();
  return failures;
}
MITCAD_UNIT_TEST(pickerRowsTests);
