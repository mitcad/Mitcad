// SPDX-License-Identifier: MIT
// Rename's fx on the Browser's component and body rows (mitcad#3861): a
// BrowserPanel built from a snapshot. The rename editor of a component's
// row (an occurrence's and the root's too) and of a body's row has the fx
// button at its end; its tooltip names the saved formula, or offers one;
// clicking it ends the editing without a rename and asks for the row's
// name formula (nameFormulaRequested). A row whose name is not its
// formula's value says why as the editor opens. Typing a name stays the
// literal rename.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>

#include <QAbstractItemDelegate>
#include <QAction>
#include <QLineEdit>
#include <QList>
#include <QTreeWidget>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_name_formula.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kProblem = QStringLiteral("another body of the component already has this name");

// Root (C0) with its body Oak top (F2.b0, named by a formula that gives a
// taken name now), Panel 600 mm (C1, named by a formula) placed once as
// O1, and Bracket (C2, a literal name) placed once as O2.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Component panel;
  panel.uid = QStringLiteral("C1");
  panel.name = QStringLiteral("Panel 600 mm");
  panel.nameFormula = QStringLiteral("'Panel ' & Width");
  snapshot.components.append(panel);
  DocumentSnapshot::Component bracket;
  bracket.uid = QStringLiteral("C2");
  bracket.name = QStringLiteral("Bracket");
  snapshot.components.append(bracket);
  DocumentSnapshot::Body top;
  top.uid = QStringLiteral("F2.b0");
  top.name = QStringLiteral("Oak top");
  top.nameFormula = QStringLiteral("concat(Wood; ' top')");
  top.nameProblem = kProblem;
  top.component = QStringLiteral("C0");
  top.visible = true;
  snapshot.bodies.insert(top.uid, top);
  int number = 0;
  for (const DocumentSnapshot::Component& placed : {panel, bracket}) {
    ++number;
    DocumentSnapshot::Occurrence occurrence;
    occurrence.uid = QStringLiteral("O%1").arg(number);
    occurrence.path = occurrence.uid;
    occurrence.name = placed.name + QStringLiteral(":1");
    occurrence.component = placed.uid;
    snapshot.occurrences.append(occurrence);
  }
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

BrowserNode rowAt(const BrowserPanel& panel, const QString& path) {
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.path == path) {
      return row.node;
    }
  }
  return BrowserNode();
}

QLineEdit* startRename(BrowserPanel& panel, QTreeWidget* tree, const QString& path) {
  const BrowserNode node = rowAt(panel, path);
  if (!node.isValid() || tree == nullptr) {
    return nullptr;
  }
  panel.startRename(node);
  return qobject_cast<QLineEdit*>(tree->indexWidget(tree->currentIndex()));
}

// The editor's fx button, null without one.
QAction* fxOf(QLineEdit* editor) {
  if (editor == nullptr) {
    return nullptr;
  }
  for (QAction* action : editor->actions()) {
    if (action->objectName() == QStringLiteral("browserNameFormula")) {
      return action;
    }
  }
  return nullptr;
}

void fxTests() {
  BrowserPanel panel;
  QVector<BrowserNode> requested;
  QStringList renamed;
  QObject::connect(&panel, &BrowserPanel::nameFormulaRequested, &panel,
                   [&requested](const BrowserNode& node) { requested.append(node); });
  QObject::connect(&panel, &BrowserPanel::renamed, &panel,
                   [&renamed](const BrowserNode&, const QString& name) { renamed << name; });
  panel.rebuild(design(), false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }

  // An occurrence of a component named by a formula: the editor holds the
  // evaluated name, its fx names the saved formula.
  QLineEdit* editor = startRename(panel, tree, QStringLiteral("Root/Panel 600 mm:1"));
  CHECK(editor != nullptr);
  QAction* fx = fxOf(editor);
  CHECK(fx != nullptr);
  if (editor == nullptr || fx == nullptr) {
    return;
  }
  CHECK(editor->text() == QStringLiteral("Panel 600 mm"));
  CHECK(fx->toolTip().contains(QStringLiteral("'Panel ' & Width")));
  CHECK(editor->toolTip().isEmpty());
  // fx: the editing ends without a rename, and the row's formula is asked
  // for.
  fx->trigger();
  CHECK(!panel.cancelEditing()); // no editor open any more
  CHECK(renamed.isEmpty());
  CHECK(requested.size() == 1);
  if (requested.size() == 1) {
    CHECK(requested.first().type == BrowserNode::Type::Component);
    CHECK(requested.first().uid == QStringLiteral("C1"));
  }

  // A literal name offers a formula; typing a name is still a rename.
  requested.clear();
  editor = startRename(panel, tree, QStringLiteral("Root/Bracket:1"));
  fx = fxOf(editor);
  CHECK(fx != nullptr && fx->toolTip() == BrowserPanel::tr("Name by a formula (fx)"));
  if (editor != nullptr) {
    editor->setText(QStringLiteral("Mount"));
    emit tree->itemDelegate()->commitData(editor);
    emit tree->itemDelegate()->closeEditor(editor, QAbstractItemDelegate::NoHint);
  }
  CHECK(renamed == QStringList{QStringLiteral("Mount")});
  CHECK(requested.isEmpty());

  // The root's row has it too.
  editor = startRename(panel, tree, QStringLiteral("Root"));
  CHECK(fxOf(editor) != nullptr);
  panel.cancelEditing();

  // A body whose formula gives a taken name now: the editor says why.
  editor = startRename(panel, tree, QStringLiteral("Root/Bodies/Oak top"));
  fx = fxOf(editor);
  CHECK(fx != nullptr);
  if (editor == nullptr || fx == nullptr) {
    return;
  }
  CHECK(editor->text() == QStringLiteral("Oak top"));
  CHECK(fx->toolTip().contains(QStringLiteral("concat(Wood; ' top')")));
  CHECK(editor->toolTip().contains(kProblem));
  fx->trigger();
  CHECK(requested.size() == 1 && requested.first().type == BrowserNode::Type::Body &&
        requested.first().uid == QStringLiteral("F2.b0"));
}

} // namespace

int browserNameFormulaTests() {
  failures = 0;
  fxTests();
  return failures;
}
MITCAD_UNIT_TEST(browserNameFormulaTests);
