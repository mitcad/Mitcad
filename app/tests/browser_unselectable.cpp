// SPDX-License-Identifier: MIT
// Selectable of the Browser's body and sketch rows (mitcad#3244, GitHub
// mitcad/Mitcad#830): DocumentSnapshot::unselectableHas by owner and
// occurrence, and a BrowserPanel built from a snapshot with Tower (a root
// body), Upper (a root sketch) and Peg:1's body unselectable: exactly those
// rows are marked (not Plate, not Lower, not Peg:2's body of the same
// component), and while any row is marked every row with a Classic eye
// keeps the marker's slot, so that the eyes stay in one line; without any,
// the slot goes. A placed component's row (mitcad#5140) is marked while its
// occurrence or anything inside it is unselectable
// (DocumentSnapshot::unselectableInside).
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>

#include <QAbstractItemModel>
#include <QModelIndex>
#include <QSize>
#include <QString>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTreeWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_unselectable.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The delegate's protected initStyleOption, named through a class that
// makes it public.
struct StyleOptionAccess : QStyledItemDelegate {
  using QStyledItemDelegate::initStyleOption;
};
using InitStyleOption = void (QStyledItemDelegate::*)(QStyleOptionViewItem*, const QModelIndex&) const;

// The width of a row's decoration (its marker's slot, eye and icon) as its
// delegate lays it out, at 16 px icons; 0 without the row.
int decorationWidth(QTreeWidget* tree, const QString& name) {
  const QAbstractItemModel* model = tree->model();
  const QModelIndexList found =
      model->match(model->index(0, 0), Qt::DisplayRole, name, 1, Qt::MatchExactly | Qt::MatchRecursive);
  const auto* delegate = qobject_cast<const QStyledItemDelegate*>(tree->itemDelegate());
  if (found.isEmpty() || delegate == nullptr) {
    return 0;
  }
  QStyleOptionViewItem option;
  option.initFrom(tree);
  option.widget = tree;
  option.decorationSize = QSize(16, 16);
  const InitStyleOption initStyleOption = &StyleOptionAccess::initStyleOption;
  (delegate->*initStyleOption)(&option, found.first());
  return option.decorationSize.width();
}

DocumentSnapshot::Body body(const QString& uid, const QString& name, const QString& owner) {
  DocumentSnapshot::Body made;
  made.uid = uid;
  made.name = name;
  made.component = owner;
  made.visible = true;
  return made;
}

DocumentSnapshot::Feature sketch(const QString& uid, const QString& name, int index) {
  DocumentSnapshot::Feature made;
  made.uid = uid;
  made.name = name;
  made.type = QStringLiteral("sketch");
  made.status = QStringLiteral("ok");
  made.component = QStringLiteral("C0");
  made.index = index;
  return made;
}

DocumentSnapshot::Occurrence peg(const QString& uid, const QString& name) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.name = name;
  made.path = uid;
  made.component = QStringLiteral("C1");
  made.visible = true;
  return made;
}

SelectionItem entry(SelectKind kind, const QString& owner, const QString& occurrence = QString()) {
  SelectionItem made;
  made.kind = kind;
  made.owner = owner;
  made.occurrence = occurrence;
  return made;
}

// Root (C0) with Plate (F1.b0), Tower (F2.b0), the sketches Upper (F4) and
// Lower (F5); Peg (C1) with Peg body (F3.b0), placed as Peg:1 (O1) and
// Peg:2 (O2).
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Component pegComponent;
  pegComponent.uid = QStringLiteral("C1");
  pegComponent.name = QStringLiteral("Peg");
  pegComponent.bodies << QStringLiteral("F3.b0");
  snapshot.components.append(pegComponent);
  snapshot.bodies.insert(QStringLiteral("F1.b0"),
                         body(QStringLiteral("F1.b0"), QStringLiteral("Plate"), QStringLiteral("C0")));
  snapshot.bodies.insert(QStringLiteral("F2.b0"),
                         body(QStringLiteral("F2.b0"), QStringLiteral("Tower"), QStringLiteral("C0")));
  snapshot.bodies.insert(QStringLiteral("F3.b0"),
                         body(QStringLiteral("F3.b0"), QStringLiteral("Peg body"), QStringLiteral("C1")));
  snapshot.features.append(sketch(QStringLiteral("F4"), QStringLiteral("Upper"), 0));
  snapshot.features.append(sketch(QStringLiteral("F5"), QStringLiteral("Lower"), 1));
  snapshot.marker = 2;
  snapshot.occurrences.append(peg(QStringLiteral("O1"), QStringLiteral("Peg:1")));
  snapshot.occurrences.append(peg(QStringLiteral("O2"), QStringLiteral("Peg:2")));
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

// Whether the panel's row of an item (a body or a sketch, by uid, in an
// occurrence) is marked unselectable; `found` says whether it has one.
bool marked(const BrowserPanel& panel, BrowserNode::Type type, const QString& uid, const QString& occurrence,
            bool* found) {
  *found = false;
  bool unselectable = false;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.type == type && row.node.uid == uid && row.node.occurrence == occurrence &&
        !row.node.isSetMember()) {
      *found = true;
      unselectable = unselectable || row.node.unselectable;
    }
  }
  return unselectable;
}

void snapshotTests() {
  const Selection unselectable = {entry(SelectKind::Body, QStringLiteral("F2.b0")),
                                  entry(SelectKind::Sketch, QStringLiteral("F4")),
                                  entry(SelectKind::Body, QStringLiteral("F3.b0"), QStringLiteral("O1"))};
  CHECK(DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F2.b0"), QString()));
  CHECK(DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F4"), QString()));
  CHECK(DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F3.b0"), QStringLiteral("O1")));
  // Not the other occurrence, not the root's place of an occurrence's body,
  // not the other body or sketch.
  CHECK(!DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F3.b0"), QStringLiteral("O2")));
  CHECK(!DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F3.b0"), QString()));
  CHECK(!DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F2.b0"), QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F1.b0"), QString()));
  CHECK(!DocumentSnapshot::unselectableHas(unselectable, QStringLiteral("F5"), QString()));
  CHECK(!DocumentSnapshot::unselectableHas(Selection(), QStringLiteral("F2.b0"), QString()));
}

void rowTests() {
  DocumentSnapshot snapshot = design();
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  // Nothing unselectable: no row marked, no slot.
  bool found = false;
  CHECK(!marked(panel, BrowserNode::Type::Body, QStringLiteral("F2.b0"), QString(), &found));
  CHECK(found);
  const int plain = decorationWidth(tree, QStringLiteral("Plate"));
  CHECK(plain > 0);
  CHECK(decorationWidth(tree, QStringLiteral("Tower")) == plain);

  snapshot.unselectable = {entry(SelectKind::Body, QStringLiteral("F2.b0")),
                           entry(SelectKind::Sketch, QStringLiteral("F4")),
                           entry(SelectKind::Body, QStringLiteral("F3.b0"), QStringLiteral("O1"))};
  panel.rebuild(snapshot, false);
  CHECK(marked(panel, BrowserNode::Type::Body, QStringLiteral("F2.b0"), QString(), &found));
  CHECK(found);
  CHECK(!marked(panel, BrowserNode::Type::Body, QStringLiteral("F1.b0"), QString(), &found));
  CHECK(found);
  CHECK(marked(panel, BrowserNode::Type::Sketch, QStringLiteral("F4"), QString(), &found));
  CHECK(found);
  CHECK(!marked(panel, BrowserNode::Type::Sketch, QStringLiteral("F5"), QString(), &found));
  CHECK(found);
  // One occurrence of Peg marked, the other not.
  CHECK(marked(panel, BrowserNode::Type::Body, QStringLiteral("F3.b0"), QStringLiteral("O1"), &found));
  CHECK(found);
  CHECK(!marked(panel, BrowserNode::Type::Body, QStringLiteral("F3.b0"), QStringLiteral("O2"), &found));
  CHECK(found);
  // The marker's slot on every row with an eye, marked or not: the eyes
  // stay in one line.
  tree = panel.findChild<QTreeWidget*>();
  const int slotted = decorationWidth(tree, QStringLiteral("Tower"));
  CHECK(slotted > plain);
  CHECK(decorationWidth(tree, QStringLiteral("Plate")) == slotted);
  CHECK(decorationWidth(tree, QStringLiteral("Upper")) == slotted);
  CHECK(decorationWidth(tree, QStringLiteral("Lower")) == slotted);

  // Selectable again: no row marked, the slot gone.
  snapshot.unselectable.clear();
  panel.rebuild(snapshot, false);
  tree = panel.findChild<QTreeWidget*>();
  CHECK(!marked(panel, BrowserNode::Type::Body, QStringLiteral("F2.b0"), QString(), &found));
  CHECK(!marked(panel, BrowserNode::Type::Body, QStringLiteral("F3.b0"), QStringLiteral("O1"), &found));
  CHECK(decorationWidth(tree, QStringLiteral("Tower")) == plain);
}

// Whether the panel's row of a placed component (by its occurrence path) is
// marked unselectable; `found` says whether it has one.
bool componentMarked(const BrowserPanel& panel, const QString& occurrence, bool* found) {
  *found = false;
  bool unselectable = false;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.type == BrowserNode::Type::Component && row.node.occurrence == occurrence &&
        !row.node.isSetMember()) {
      *found = true;
      unselectable = unselectable || row.node.unselectable;
    }
  }
  return unselectable;
}

// A component's Selectable covers what its occurrence places (mitcad#5140):
// DocumentSnapshot::unselectableInside sees its own entry, a body's or a
// sketch's in it and any entry of an occurrence inside it, not those of
// another occurrence (also not O10 beside O1) nor the root's; the component
// row is marked for any of them, the other placement's row not.
void componentTests() {
  const Selection body = {entry(SelectKind::Body, QStringLiteral("F3.b0"), QStringLiteral("O1"))};
  CHECK(DocumentSnapshot::unselectableInside(body, QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::unselectableInside(body, QStringLiteral("O2")));
  CHECK(!DocumentSnapshot::unselectableInside(body, QString()));
  CHECK(!DocumentSnapshot::unselectableOccurrence(body, QStringLiteral("O1")));
  const Selection nested = {entry(SelectKind::Component, QString(), QStringLiteral("O1/O4")),
                            entry(SelectKind::Sketch, QStringLiteral("F7"), QStringLiteral("O2/O5/O6")),
                            entry(SelectKind::Body, QStringLiteral("F2.b0"))};
  CHECK(DocumentSnapshot::unselectableInside(nested, QStringLiteral("O1")));
  CHECK(DocumentSnapshot::unselectableInside(nested, QStringLiteral("O1/O4")));
  CHECK(DocumentSnapshot::unselectableInside(nested, QStringLiteral("O2")));
  CHECK(DocumentSnapshot::unselectableInside(nested, QStringLiteral("O2/O5")));
  CHECK(!DocumentSnapshot::unselectableInside(nested, QStringLiteral("O2/O6")));
  CHECK(!DocumentSnapshot::unselectableInside(nested, QStringLiteral("O3")));
  const Selection beside = {entry(SelectKind::Body, QStringLiteral("F3.b0"), QStringLiteral("O10"))};
  CHECK(!DocumentSnapshot::unselectableInside(beside, QStringLiteral("O1")));

  DocumentSnapshot snapshot = design();
  BrowserPanel panel;
  bool found = false;
  // Peg:1's body out: Peg:1's row marked too, Peg:2's not.
  snapshot.unselectable = body;
  panel.rebuild(snapshot, false);
  CHECK(componentMarked(panel, QStringLiteral("O1"), &found));
  CHECK(found);
  CHECK(!componentMarked(panel, QStringLiteral("O2"), &found));
  CHECK(found);
  // Peg:2's own entry: its row marked, Peg:1's no longer.
  snapshot.unselectable = {entry(SelectKind::Component, QString(), QStringLiteral("O2"))};
  panel.rebuild(snapshot, false);
  CHECK(!componentMarked(panel, QStringLiteral("O1"), &found));
  CHECK(componentMarked(panel, QStringLiteral("O2"), &found));
  // A root body alone marks neither component.
  snapshot.unselectable = {entry(SelectKind::Body, QStringLiteral("F2.b0"))};
  panel.rebuild(snapshot, false);
  CHECK(!componentMarked(panel, QStringLiteral("O1"), &found));
  CHECK(!componentMarked(panel, QStringLiteral("O2"), &found));
}

} // namespace

int browserUnselectableTests() {
  snapshotTests();
  rowTests();
  componentTests();
  return failures;
}
MITCAD_UNIT_TEST(browserUnselectableTests);
