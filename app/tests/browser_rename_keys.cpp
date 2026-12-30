// SPDX-License-Identifier: MIT
// The Browser's keyboard row after a rename (mitcad#2687): a BrowserPanel
// built from a snapshot, a row renamed in the tree as its editor does, and
// the rows rebuilt from the renamed design as the rename's refresh does.
// The renamed row stays the current and selected row, so the first Up or
// Down goes to the row above or below it, not from the root. A body's row
// keeps its key; a selection set's row, whose key holds its name, comes
// back under a new key. A refused rename keeps the row with its old name.
// And after New Component (mitcad#7598): the new row takes the keyboard.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/ChromeStyle.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLineEdit>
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

// Root with Frame (C1) placed twice, Frame:1 (O1) and Frame:2 (O2); `made`:
// with the new Component1 (C2) in it, active, one occurrence (O3) shown in
// both.
DocumentSnapshot frames(bool made) {
  DocumentSnapshot snapshot;
  const auto addComponent = [&snapshot](const QString& uid, const QString& name) {
    DocumentSnapshot::Component component;
    component.uid = uid;
    component.name = name;
    snapshot.components.append(component);
  };
  addComponent(QStringLiteral("C0"), QStringLiteral("Root"));
  addComponent(QStringLiteral("C1"), QStringLiteral("Frame"));
  if (made) {
    addComponent(QStringLiteral("C2"), QStringLiteral("Component1"));
  }
  for (const int number : {1, 2}) {
    DocumentSnapshot::Occurrence frame;
    frame.uid = QStringLiteral("O%1").arg(number);
    frame.path = frame.uid;
    frame.name = QStringLiteral("Frame:%1").arg(number);
    frame.component = QStringLiteral("C1");
    if (made) {
      DocumentSnapshot::Occurrence inside;
      inside.uid = QStringLiteral("O3");
      inside.path = frame.path + QStringLiteral("/O3");
      inside.name = QStringLiteral("Component1:1");
      inside.component = QStringLiteral("C2");
      frame.children.append(inside);
    }
    snapshot.occurrences.append(frame);
  }
  snapshot.activeComponent = made ? QStringLiteral("C2") : QStringLiteral("C0");
  return snapshot;
}

// New Component on the row Frame:2 while Root is the current row
// (mitcad#7598): the new row in that branch, its folded parent opened, is
// the current and only selected row with the keyboard, and F2 edits its
// component's name; the other branch stays folded.
void newComponentTests(ChromeStyle style, bool highlight) {
  BrowserPanel panel;
  panel.setHighlightActive(highlight);
  panel.resize(360, 720);
  panel.rebuild(frames(false), false);
  panel.show();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  const int failedBefore = failures;
  tree->setCurrentItem(tree->topLevelItem(0));
  const DocumentSnapshot after = frames(true);
  panel.rebuild(after, false);
  QTreeWidgetItem* first = rowNamed(tree, QStringLiteral("Frame:1"));
  QTreeWidgetItem* second = rowNamed(tree, QStringLiteral("Frame:2"));
  CHECK(first != nullptr && second != nullptr);
  if (first == nullptr || second == nullptr) {
    return;
  }
  first->setExpanded(false);
  second->setExpanded(false);

  const QString path = after.occurrencePathNear(QStringLiteral("O3"), QStringLiteral("O2"));
  CHECK(path == QStringLiteral("O2/O3"));
  CHECK(panel.focusComponentRow(QStringLiteral("C2"), path));
  QTreeWidgetItem* current = tree->currentItem();
  CHECK(current != nullptr && current->parent() == second);
  CHECK(tree->selectedItems() == QList<QTreeWidgetItem*>{current});
  CHECK(second->isExpanded());
  CHECK(!first->isExpanded());
  CHECK(panel.focusWidget() == tree);
  press(tree, Qt::Key_F2);
  const auto* editor = qobject_cast<QLineEdit*>(tree->indexWidget(tree->currentIndex()));
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Component1"));
  CHECK(tree->currentItem() == current);
  if (failures != failedBefore) {
    std::fprintf(stderr, "browser_rename_keys.cpp: the failures above: New Component, %s, highlight %s\n",
                 style == ChromeStyle::Floating ? "Floating" : "Docked", highlight ? "on" : "off");
  }
}

void newComponentCases() {
  const ChromeStyle was = chromeStyle();
  for (const ChromeStyle style : {ChromeStyle::Floating, ChromeStyle::Docked}) {
    setChromeStyle(style);
    for (const bool highlight : {false, true}) {
      newComponentTests(style, highlight);
    }
  }
  setChromeStyle(was);
  // Made beside a component that takes none, itself in Frame:2: the row in
  // that branch; no branch named: the first.
  const DocumentSnapshot after = frames(true);
  CHECK(after.occurrencePathNear(QStringLiteral("O3"), QStringLiteral("O2/O4")) == QStringLiteral("O2/O3"));
  CHECK(after.occurrencePathNear(QStringLiteral("O3"), QString()) == QStringLiteral("O1/O3"));
}

} // namespace

int browserRenameKeysTests() {
  failures = 0;
  renameTests();
  refusedTests();
  newComponentCases();
  return failures;
}
MITCAD_UNIT_TEST(browserRenameKeysTests);
