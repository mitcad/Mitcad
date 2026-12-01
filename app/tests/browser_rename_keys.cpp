// SPDX-License-Identifier: MIT
// The Browser's keyboard row after a rename (mitcad#2687): a BrowserPanel
// built from a snapshot, a row renamed in the tree as its editor does, and
// the rows rebuilt from the renamed design as the rename's refresh does.
// The renamed row stays the current and selected row, so the first Up or
// Down goes to the row above or below it, not from the root. A body's row
// keeps its key; a selection set's row, whose key holds its name, comes
// back under a new key. A refused rename keeps the row with its old name.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QList>
#include <QObject>
#include <QString>
#include <QTreeWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_rename_keys.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Root (C0) with the bodies Base (F2.b0), `lidName` (F3.b0) and Tray
// (F4.b0); the
// selection sets Favourites (linking Base) and `setName` (empty).
DocumentSnapshot design(const QString& lidName, const QString& setName) {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F2.b0") << QStringLiteral("F3.b0") << QStringLiteral("F4.b0");
  snapshot.components.append(root);
  const auto addBody = [&snapshot](const QString& uid, const QString& name) {
    DocumentSnapshot::Body body;
    body.uid = uid;
    body.name = name;
    body.component = QStringLiteral("C0");
    body.visible = true;
    snapshot.bodies.insert(body.uid, body);
  };
  addBody(QStringLiteral("F2.b0"), QStringLiteral("Base"));
  addBody(QStringLiteral("F3.b0"), lidName);
  // After it, by order and by name: the Bodies folder is the tree's last,
  // and the renamed body needs a row below it.
  addBody(QStringLiteral("F4.b0"), QStringLiteral("Tray"));
  snapshot.activeComponent = QStringLiteral("C0");
  const QJsonObject base{{QStringLiteral("kind"), QStringLiteral("body")},
                         {QStringLiteral("body"), QStringLiteral("F2.b0")},
                         {QStringLiteral("name"), QStringLiteral("Base")},
                         {QStringLiteral("occurrence"), QString()},
                         {QStringLiteral("component"), QStringLiteral("C0")},
                         {QStringLiteral("exists"), true},
                         {QStringLiteral("active"), true}};
  snapshot.selectionSets =
      QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                             {QStringLiteral("members"), QJsonArray{base}}},
                 QJsonObject{{QStringLiteral("name"), setName}, {QStringLiteral("members"), QJsonArray()}}};
  return snapshot;
}

// The only row with this name, anywhere in the tree.
QTreeWidgetItem* rowNamed(QTreeWidget* tree, const QString& name) {
  const QList<QTreeWidgetItem*> found = tree->findItems(name, Qt::MatchExactly | Qt::MatchRecursive, 0);
  return found.size() == 1 ? found.first() : nullptr;
}

void press(QTreeWidget* tree, Qt::Key key) {
  QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier);
  QCoreApplication::sendEvent(tree, &event);
}

// Renames the row named `from` to `to` in the tree, as F2 and Enter do
// (the row current and selected, its name typed), rebuilds the rows from
// `after`, and presses `key`: the row above or below the renamed one is
// then the current and only selected row.
void renameThenMove(const QString& from, const QString& to, const DocumentSnapshot& before,
                    const DocumentSnapshot& after, Qt::Key key) {
  BrowserPanel panel;
  panel.rebuild(before, false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  QTreeWidgetItem* row = rowNamed(tree, from);
  CHECK(row != nullptr);
  if (row == nullptr) {
    return;
  }
  // Its folders open, so that it has rows above and below.
  for (QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
    parent->setExpanded(true);
  }
  QString renamedTo;
  QObject::connect(&panel, &BrowserPanel::renamed, &panel,
                   [&renamedTo](const BrowserNode&, const QString& name) { renamedTo = name; });
  tree->setCurrentItem(row, 0); // as F2 does before its editor opens
  row->setText(0, to);          // the editor's Enter
  CHECK(renamedTo == to);

  panel.rebuild(after, false); // the rename's refresh
  QTreeWidgetItem* renamed = rowNamed(tree, to);
  CHECK(renamed != nullptr);
  if (renamed == nullptr) {
    return;
  }
  // The renamed row: current and the only one selected, as before.
  CHECK(tree->currentItem() == renamed);
  CHECK(renamed->isSelected());
  CHECK(tree->selectedItems().size() == 1);
  QTreeWidgetItem* next = key == Qt::Key_Up ? tree->itemAbove(renamed) : tree->itemBelow(renamed);
  CHECK(next != nullptr);
  CHECK(next != tree->topLevelItem(0)); // not the root
  press(tree, key);
  CHECK(tree->currentItem() == next);
  CHECK(next != nullptr && next->isSelected());
  CHECK(tree->selectedItems().size() == 1);
}

// renameThenMove, naming the case when one of its checks failed.
void renameThenMoveCase(const QString& from, const QString& to, const DocumentSnapshot& before,
                        const DocumentSnapshot& after, Qt::Key key) {
  const int failedBefore = failures;
  renameThenMove(from, to, before, after, key);
  if (failures != failedBefore) {
    std::fprintf(stderr, "browser_rename_keys.cpp: the failures above: %s renamed to %s, then %s\n",
                 qPrintable(from), qPrintable(to), key == Qt::Key_Up ? "Up" : "Down");
  }
}

void renameTests() {
  const QString lid = QStringLiteral("Lid");
  const QString cover = QStringLiteral("Cover");
  const QString zeta = QStringLiteral("Zeta");
  const QString zulu = QStringLiteral("Zulu"); // after Favourites as Zeta: the same place
  // A body's row: its key stays.
  renameThenMoveCase(lid, cover, design(lid, zeta), design(cover, zeta), Qt::Key_Up);
  renameThenMoveCase(lid, cover, design(lid, zeta), design(cover, zeta), Qt::Key_Down);
  // A selection set's row: its key holds its name.
  renameThenMoveCase(zeta, zulu, design(lid, zeta), design(lid, zulu), Qt::Key_Up);
  renameThenMoveCase(zeta, zulu, design(lid, zeta), design(lid, zulu), Qt::Key_Down);
}

// A refused rename: the rows rebuilt from the design as it was, the row
// with its old name current and selected, not the other row that has the
// name it was to take.
void refusedTests() {
  BrowserPanel panel;
  const QString zeta = QStringLiteral("Zeta");
  panel.rebuild(design(QStringLiteral("Lid"), zeta), false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  QTreeWidgetItem* row = rowNamed(tree, zeta);
  CHECK(row != nullptr);
  if (row == nullptr) {
    return;
  }
  tree->setCurrentItem(row, 0);
  row->setText(0, QStringLiteral("Favourites")); // a taken name: refused
  panel.rebuild(design(QStringLiteral("Lid"), zeta), false);
  QTreeWidgetItem* again = rowNamed(tree, zeta);
  CHECK(again != nullptr);
  CHECK(tree->currentItem() == again);
  CHECK(again != nullptr && again->isSelected());
  CHECK(tree->selectedItems().size() == 1);
}

} // namespace

int browserRenameKeysTests() {
  failures = 0;
  renameTests();
  refusedTests();
  return failures;
}
MITCAD_UNIT_TEST(browserRenameKeysTests);
