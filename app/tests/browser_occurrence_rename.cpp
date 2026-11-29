// SPDX-License-Identifier: MIT
// Rename on an occurrence's Browser row (mitcad#2692): a BrowserPanel built
// from a snapshot. F2 and the menus' Rename (BrowserPanel::startRename) on
// Bracket:2 start with the component's stored name, Bracket, all of it
// selected; a new name is the component's rename and the row keeps its
// label until the model relabels it; the same name, no name or a cancel is
// no rename. A stored name that itself ends in `:2` stays whole, a
// selection set's link to an occurrence is renamed the same way, and the
// root's and a body's rows are renamed by their labels as before.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>

#include <QAbstractItemDelegate>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QList>
#include <QStringList>
#include <QTreeWidget>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_occurrence_rename.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Root (C0) with its body Plate (F2.b0) and the component `name` (C1)
// placed twice: <name>:1 (O1) and <name>:2 (O2). The set Picks links O2.
DocumentSnapshot design(const QString& name) {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Component bracket;
  bracket.uid = QStringLiteral("C1");
  bracket.name = name;
  snapshot.components.append(bracket);
  DocumentSnapshot::Body plate;
  plate.uid = QStringLiteral("F2.b0");
  plate.name = QStringLiteral("Plate");
  plate.component = QStringLiteral("C0");
  plate.visible = true;
  snapshot.bodies.insert(plate.uid, plate);
  for (const int number : {1, 2}) {
    DocumentSnapshot::Occurrence placed;
    placed.uid = QStringLiteral("O%1").arg(number);
    placed.path = placed.uid;
    placed.name = QStringLiteral("%1:%2").arg(name).arg(number);
    placed.component = QStringLiteral("C1");
    snapshot.occurrences.append(placed);
  }
  const QJsonObject member{{QStringLiteral("kind"), QStringLiteral("component")},
                           {QStringLiteral("name"), QStringLiteral("%1:2").arg(name)},
                           {QStringLiteral("occurrence"), QStringLiteral("O2")},
                           {QStringLiteral("component"), QStringLiteral("C1")},
                           {QStringLiteral("exists"), true},
                           {QStringLiteral("active"), true}};
  snapshot.selectionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Picks")},
                                                  {QStringLiteral("members"), QJsonArray{member}}}};
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

// The labels of the rows of the occurrences (under the root, not in the set).
QStringList occurrenceLabels(const BrowserPanel& panel) {
  QStringList labels;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.type == BrowserNode::Type::Component && !row.node.occurrence.isEmpty() &&
        !row.node.isSetMember()) {
      labels << row.node.name;
    }
  }
  return labels;
}

BrowserNode rowAt(const BrowserPanel& panel, const QString& path) {
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.path == path) {
      return row.node;
    }
  }
  return BrowserNode();
}

QString labelAt(const BrowserPanel& panel, const QString& path) { return rowAt(panel, path).name; }

// Rename started on the row at `path` as F2 and the menus' Rename start it;
// its editor, null when none opened.
QLineEdit* startRename(BrowserPanel& panel, QTreeWidget* tree, const QString& path) {
  const BrowserNode node = rowAt(panel, path);
  if (!node.isValid() || tree == nullptr) {
    return nullptr;
  }
  panel.startRename(node);
  return qobject_cast<QLineEdit*>(tree->indexWidget(tree->currentIndex()));
}

// Return pressed with `text` in the editor: its data committed, then closed.
void accept(QTreeWidget* tree, QLineEdit* editor, const QString& text) {
  editor->setText(text);
  QAbstractItemDelegate* delegate = tree->itemDelegate();
  emit delegate->commitData(editor);
  emit delegate->closeEditor(editor, QAbstractItemDelegate::NoHint);
}

struct Renamed {
  BrowserNode node;
  QString name;
};

void occurrenceRowTests() {
  BrowserPanel panel;
  QVector<Renamed> renames;
  QObject::connect(&panel, &BrowserPanel::renamed, &panel,
                   [&renames](const BrowserNode& node, const QString& name) { renames.append({node, name}); });
  panel.rebuild(design(QStringLiteral("Bracket")), false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  const QString second = QStringLiteral("Root/Bracket:2");
  CHECK(occurrenceLabels(panel) == QStringList({QStringLiteral("Bracket:1"), QStringLiteral("Bracket:2")}));

  // The stored name, all of it selected, not the label with its number.
  QLineEdit* editor = startRename(panel, tree, second);
  CHECK(editor != nullptr);
  if (editor == nullptr) {
    return;
  }
  CHECK(editor->text() == QStringLiteral("Bracket"));
  CHECK(editor->selectedText() == QStringLiteral("Bracket"));
  // A new name renames the component; the row keeps its label meanwhile.
  accept(tree, editor, QStringLiteral("Mount"));
  CHECK(renames.size() == 1);
  if (renames.size() == 1) {
    CHECK(renames.first().node.type == BrowserNode::Type::Component);
    CHECK(renames.first().node.uid == QStringLiteral("C1"));
    CHECK(renames.first().node.occurrence == QStringLiteral("O2"));
    CHECK(renames.first().name == QStringLiteral("Mount"));
  }
  CHECK(labelAt(panel, second) == QStringLiteral("Bracket:2"));
  // The model's answer (rename_component) relabels both occurrences.
  panel.rebuild(design(QStringLiteral("Mount")), false);
  CHECK(occurrenceLabels(panel) == QStringList({QStringLiteral("Mount:1"), QStringLiteral("Mount:2")}));
  // Each occurrence's row starts with the same stored name.
  editor = startRename(panel, tree, QStringLiteral("Root/Mount:1"));
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Mount"));
  if (editor != nullptr) {
    panel.cancelEditing();
  }

  // The original name accepted, with or without spaces, or no name: no
  // rename, the labels as they were.
  panel.rebuild(design(QStringLiteral("Bracket")), false);
  renames.clear();
  for (const QString& same : {QStringLiteral("Bracket"), QStringLiteral(" Bracket "), QStringLiteral("  ")}) {
    editor = startRename(panel, tree, second);
    CHECK(editor != nullptr);
    if (editor == nullptr) {
      return;
    }
    accept(tree, editor, same);
    CHECK(renames.isEmpty());
    CHECK(occurrenceLabels(panel) == QStringList({QStringLiteral("Bracket:1"), QStringLiteral("Bracket:2")}));
  }
  // Cancelled after typing: no rename, and the next Rename starts with the
  // stored name again.
  editor = startRename(panel, tree, second);
  CHECK(editor != nullptr);
  if (editor == nullptr) {
    return;
  }
  editor->setText(QStringLiteral("Mount"));
  CHECK(panel.cancelEditing());
  CHECK(renames.isEmpty());
  CHECK(labelAt(panel, second) == QStringLiteral("Bracket:2"));
  editor = startRename(panel, tree, second);
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Bracket"));
  // A new name that reads like the label is still the component's rename.
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("Bracket:2"));
  }
  CHECK(renames.size() == 1 && renames.first().name == QStringLiteral("Bracket:2"));
  CHECK(labelAt(panel, second) == QStringLiteral("Bracket:2"));
}

void storedSuffixTests() {
  // A component stored as `Mount:2`: its occurrences Mount:2:1 and
  // Mount:2:2, and Rename edits `Mount:2` whole.
  BrowserPanel panel;
  QStringList names;
  QObject::connect(&panel, &BrowserPanel::renamed, &panel,
                   [&names](const BrowserNode&, const QString& name) { names << name; });
  panel.rebuild(design(QStringLiteral("Mount:2")), false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(occurrenceLabels(panel) == QStringList({QStringLiteral("Mount:2:1"), QStringLiteral("Mount:2:2")}));
  QLineEdit* editor = startRename(panel, tree, QStringLiteral("Root/Mount:2:2"));
  CHECK(editor != nullptr);
  if (editor == nullptr) {
    return;
  }
  CHECK(editor->text() == QStringLiteral("Mount:2"));
  CHECK(editor->selectedText() == QStringLiteral("Mount:2"));
  accept(tree, editor, QStringLiteral("Mount:2"));
  CHECK(names.isEmpty());
  editor = startRename(panel, tree, QStringLiteral("Root/Mount:2:2"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("Mount:3"));
  }
  CHECK(names == QStringList{QStringLiteral("Mount:3")});
}

void otherRowTests() {
  BrowserPanel panel;
  QVector<Renamed> renames;
  QObject::connect(&panel, &BrowserPanel::renamed, &panel,
                   [&renames](const BrowserNode& node, const QString& name) { renames.append({node, name}); });
  panel.rebuild(design(QStringLiteral("Bracket")), false);
  auto* tree = panel.findChild<QTreeWidget*>();

  // A selection set's link to Bracket:2 renames the component the same way.
  const QString link = QStringLiteral("Root/Selection Sets/Picks/Bracket:2");
  CHECK(rowAt(panel, link).isSetMember());
  QLineEdit* editor = startRename(panel, tree, link);
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Bracket"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("Mount"));
  }
  CHECK(renames.size() == 1 && renames.first().name == QStringLiteral("Mount") &&
        renames.first().node.uid == QStringLiteral("C1"));
  CHECK(labelAt(panel, link) == QStringLiteral("Bracket:2"));

  // The root's row and a body's: their labels, as before.
  renames.clear();
  editor = startRename(panel, tree, QStringLiteral("Root"));
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Root"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("Assembly"));
  }
  CHECK(renames.size() == 1 && renames.first().name == QStringLiteral("Assembly") &&
        renames.first().node.occurrence.isEmpty());
  renames.clear();
  editor = startRename(panel, tree, QStringLiteral("Root/Bodies/Plate"));
  CHECK(editor != nullptr && editor->text() == QStringLiteral("Plate"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("Base"));
  }
  CHECK(renames.size() == 1 && renames.first().name == QStringLiteral("Base") &&
        renames.first().node.type == BrowserNode::Type::Body);
  // No name for a body: no rename, its label back.
  renames.clear();
  panel.rebuild(design(QStringLiteral("Bracket")), false);
  editor = startRename(panel, tree, QStringLiteral("Root/Bodies/Plate"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral(" "));
  }
  CHECK(renames.isEmpty());
  CHECK(labelAt(panel, QStringLiteral("Root/Bodies/Plate")) == QStringLiteral("Plate"));
}

} // namespace

int browserOccurrenceRenameTests() {
  failures = 0;
  occurrenceRowTests();
  storedSuffixTests();
  otherRowTests();
  return failures;
}
MITCAD_UNIT_TEST(browserOccurrenceRenameTests);
