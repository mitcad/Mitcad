// SPDX-License-Identifier: MIT
// The browser rows' item data roles (mitcad#1143): a BrowserPanel built
// from a snapshot, each row's look as its name delegate gives it
// (initStyleOption). A shown transparent body keeps the plain text colour
// (its transparency once read as a colour role, the name in error red) and
// has the half-open eye; a visible body inside a hidden occurrence is
// greyed (its grey name role once read as transparent) and has the dimmed
// closed eye, hidden with that occurrence (mitcad#1995).
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>
#include <utility>

#include <QAbstractItemModel>
#include <QApplication>
#include <QColor>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QModelIndex>
#include <QPalette>
#include <QSize>
#include <QStyleOptionViewItem>
#include <QStringList>
#include <QStyledItemDelegate>
#include <QTreeWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_roles.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The delegates' protected initStyleOption, named through a class that
// makes it public; called on the browser's delegate, it is that delegate's
// own (virtual).
struct StyleOptionAccess : QStyledItemDelegate {
  using QStyledItemDelegate::initStyleOption;
};
using InitStyleOption = void (QStyledItemDelegate::*)(QStyleOptionViewItem*, const QModelIndex&) const;

// A row's look: its name's colour and its light bulb's icon name (eye,
// eye-off, eye-half; empty without a bulb), and its decoration's width at
// 16 px icons (the Classic eye's markers' slots before the bulb,
// mitcad#3243, mitcad#3604).
struct Look {
  QColor text;
  QString bulb;
  int decoration = 0;
};

Look look(QTreeWidget* tree, const QModelIndex& index) {
  Look found;
  const auto* delegate = qobject_cast<const QStyledItemDelegate*>(tree->itemDelegate());
  CHECK(delegate != nullptr);
  if (delegate == nullptr || !index.isValid()) {
    return found;
  }
  QStyleOptionViewItem option;
  option.initFrom(tree);
  option.widget = tree;
  option.decorationSize = QSize(16, 16);
  const InitStyleOption initStyleOption = &StyleOptionAccess::initStyleOption;
  (delegate->*initStyleOption)(&option, index);
  found.text = option.palette.color(QPalette::Text);
  found.bulb = option.icon.name();
  found.decoration = option.decorationSize.width();
  return found;
}

// The first row with this name, anywhere in the tree.
QModelIndex rowNamed(const QTreeWidget* tree, const QString& name) {
  const QAbstractItemModel* model = tree->model();
  const QModelIndexList found =
      model->match(model->index(0, 0), Qt::DisplayRole, name, 1, Qt::MatchExactly | Qt::MatchRecursive);
  return found.isEmpty() ? QModelIndex() : found.first();
}

DocumentSnapshot::Component component(const QString& uid, const QString& name, const QString& bodyUid) {
  DocumentSnapshot::Component made;
  made.uid = uid;
  made.name = name;
  made.bodies << bodyUid;
  return made;
}

DocumentSnapshot::Body body(const QString& uid, const QString& name, const QString& owner, bool transparent) {
  DocumentSnapshot::Body made;
  made.uid = uid;
  made.name = name;
  made.component = owner;
  made.visible = true;
  made.transparent = transparent;
  return made;
}

// Root (C0) with Glass (F1.b0), shown and transparent; Bracket:1 (O1, of
// C1), hidden, with Block (F2.b0), visible and opaque.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  snapshot.components.append(component(QStringLiteral("C0"), QStringLiteral("Root"), QStringLiteral("F1.b0")));
  snapshot.components.append(component(QStringLiteral("C1"), QStringLiteral("Bracket"), QStringLiteral("F2.b0")));
  snapshot.bodies.insert(QStringLiteral("F1.b0"),
                         body(QStringLiteral("F1.b0"), QStringLiteral("Glass"), QStringLiteral("C0"), true));
  snapshot.bodies.insert(QStringLiteral("F2.b0"),
                         body(QStringLiteral("F2.b0"), QStringLiteral("Block"), QStringLiteral("C1"), false));
  DocumentSnapshot::Occurrence bracket;
  bracket.uid = QStringLiteral("O1");
  bracket.name = QStringLiteral("Bracket:1");
  bracket.path = QStringLiteral("O1");
  bracket.component = QStringLiteral("C1");
  bracket.visible = false;
  snapshot.occurrences.append(bracket);
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

void rowLookTests() {
  BrowserPanel panel;
  panel.rebuild(design(), false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  const QColor plain = tree->palette().color(QPalette::Text);

  // (a) A shown transparent body: the plain text colour, the half-open eye.
  const QModelIndex glass = rowNamed(tree, QStringLiteral("Glass"));
  CHECK(glass.isValid());
  const Look transparent = look(tree, glass);
  CHECK(transparent.text == plain);
  CHECK(transparent.bulb == QStringLiteral("eye-half"));

  // (b) A visible body inside a hidden occurrence: greyed, the dimmed
  // closed eye (mitcad#1995: hidden with Bracket:1, as Isolate's).
  const QModelIndex block = rowNamed(tree, QStringLiteral("Block"));
  CHECK(block.isValid());
  const Look greyed = look(tree, block);
  CHECK(greyed.bulb == QStringLiteral("eye-isolated"));
  CHECK(greyed.text != plain);
  // Its node names the occurrence that hides it, the eye's tooltip says so
  // and other presentations get the eye as shown.
  bool found = false;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.name == QStringLiteral("Block")) {
      found = true;
      CHECK(row.node.visible);
      CHECK(row.node.hiddenWith == QStringLiteral("Bracket:1"));
      CHECK(row.node.hiddenParents == QStringList{QStringLiteral("O1")});
      CHECK(row.eyeTip == QStringLiteral("Hidden with Bracket:1: click to show it"));
      CHECK(!row.eyeOn);
    } else if (row.node.name == QStringLiteral("Glass")) {
      CHECK(row.node.hiddenWith.isEmpty());
      CHECK(row.node.hiddenParents.isEmpty());
    }
  }
  CHECK(found);

  // The hidden occurrence's own row: the closed eye.
  const QModelIndex occurrence = rowNamed(tree, QStringLiteral("Bracket:1"));
  CHECK(occurrence.isValid());
  CHECK(look(tree, occurrence).bulb == QStringLiteral("eye-off"));
}

DocumentSnapshot::Feature timelineFeature(const QString& uid, const QString& name, const QString& type, int index,
                                   const QStringList& sketches = {}) {
  DocumentSnapshot::Feature made;
  made.uid = uid;
  made.name = name;
  made.type = type;
  made.status = QStringLiteral("ok");
  made.component = QStringLiteral("C0");
  made.index = index;
  made.sketches = sketches;
  return made;
}

// Show used sketches under their features (mitcad#1699): Sketch1 (F1) used
// by Extrude1 (F2) and Extrude2 (F3), Sketch2 (F4) by none, Sketch3 (F5) by
// Extrude3 (F6) alone; the bodies F2.b0, F3.b0, F6.b0 in the root.
DocumentSnapshot usedSketchesDesign() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root = component(QStringLiteral("C0"), QStringLiteral("Root"), QStringLiteral("F2.b0"));
  root.bodies << QStringLiteral("F3.b0") << QStringLiteral("F6.b0");
  snapshot.components.append(root);
  for (const char* uid : {"F2.b0", "F3.b0", "F6.b0"}) {
    const QString made = QString::fromLatin1(uid);
    snapshot.bodies.insert(made, body(made, QStringLiteral("Body ") + made, QStringLiteral("C0"), false));
  }
  const QString f1 = QStringLiteral("F1");
  const QString f5 = QStringLiteral("F5");
  const QString sketch = QStringLiteral("sketch");
  const QString extrude = QStringLiteral("extrude");
  snapshot.features.append(timelineFeature(f1, QStringLiteral("Sketch1"), sketch, 0));
  snapshot.features.append(timelineFeature(QStringLiteral("F2"), QStringLiteral("Extrude1"), extrude, 1, {f1}));
  snapshot.features.append(timelineFeature(QStringLiteral("F3"), QStringLiteral("Extrude2"), extrude, 2, {f1}));
  snapshot.features.append(timelineFeature(QStringLiteral("F4"), QStringLiteral("Sketch2"), sketch, 3));
  snapshot.features.append(timelineFeature(f5, QStringLiteral("Sketch3"), sketch, 4));
  snapshot.features.append(timelineFeature(QStringLiteral("F6"), QStringLiteral("Extrude3"), extrude, 5, {f5}));
  snapshot.marker = 6;
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

// The rows' paths ("Root/Features/Extrude1/Sketch1"), from the panel's
// presentation rows, and the rows by path.
QHash<QString, BrowserPanel::PresentationRow> rowsByPath(const BrowserPanel& panel) {
  QHash<QString, BrowserPanel::PresentationRow> rows;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    rows.insert(row.node.path, row);
  }
  return rows;
}

void usedSketchesTests() {
  const DocumentSnapshot snapshot = usedSketchesDesign();
  BrowserPanel panel;

  // Off (the default): every sketch in Sketches, the features under them
  // (mitcad#177), no Features folder.
  CHECK(!panel.consumeSketches());
  panel.rebuild(snapshot, false);
  QHash<QString, BrowserPanel::PresentationRow> rows = rowsByPath(panel);
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch1")));
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch2")));
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch3")));
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch1/Extrude2")));
  CHECK(!rows.contains(QStringLiteral("Root/Features")));

  // The users of each sketch: Sketch1 two, Sketch3 one, Sketch2 none.
  const QHash<QString, int> users = BrowserPanel::sketchUsers(snapshot, QStringLiteral("C0"));
  CHECK(users.value(QStringLiteral("F1")) == 2);
  CHECK(users.value(QStringLiteral("F5")) == 1);
  CHECK(!users.contains(QStringLiteral("F4")));

  // On: the Features folder; Sketch1 under Extrude1 and Extrude2, Sketch3
  // under Extrude3; Sketch2 alone left in Sketches.
  panel.setConsumeSketches(true);
  CHECK(panel.consumeSketches());
  panel.rebuild(snapshot, false);
  rows = rowsByPath(panel);
  CHECK(rows.contains(QStringLiteral("Root/Features")));
  CHECK(rows.value(QStringLiteral("Root/Features")).node.type == BrowserNode::Type::Features);
  for (const char* path : {"Root/Features/Extrude1", "Root/Features/Extrude2", "Root/Features/Extrude3"}) {
    CHECK(rows.value(QString::fromLatin1(path)).node.type == BrowserNode::Type::Feature);
  }
  const BrowserPanel::PresentationRow first = rows.value(QStringLiteral("Root/Features/Extrude1/Sketch1"));
  const BrowserPanel::PresentationRow second = rows.value(QStringLiteral("Root/Features/Extrude2/Sketch1"));
  const BrowserPanel::PresentationRow only = rows.value(QStringLiteral("Root/Features/Extrude3/Sketch3"));
  CHECK(first.node.type == BrowserNode::Type::Sketch && first.node.uid == QStringLiteral("F1"));
  CHECK(second.node.type == BrowserNode::Type::Sketch && second.node.uid == QStringLiteral("F1"));
  CHECK(first.node.feature == QStringLiteral("F2"));
  CHECK(second.node.feature == QStringLiteral("F3"));
  // Two rows of one sketch, told apart by their keys; the same item.
  CHECK(!first.key.isEmpty() && first.key != second.key);
  CHECK(first.node.item() == second.node.item());
  CHECK(only.node.type == BrowserNode::Type::Sketch && only.node.feature == QStringLiteral("F6"));
  // The shared mark's tooltip on both of Sketch1's rows, none on Sketch3's.
  CHECK(first.tooltip.contains(QStringLiteral("Used by 2 features")));
  CHECK(second.tooltip.contains(QStringLiteral("Used by 2 features")));
  CHECK(!only.tooltip.contains(QStringLiteral("Used by")));
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch2")));
  CHECK(!rows.contains(QStringLiteral("Root/Sketches/Sketch1")));
  CHECK(!rows.contains(QStringLiteral("Root/Sketches/Sketch3")));
  // No feature rows under a used sketch while on.
  for (auto it = rows.cbegin(); it != rows.cend(); ++it) {
    CHECK(!it.key().startsWith(QStringLiteral("Root/Features/Extrude1/Sketch1/")));
  }

  // Off again: as before.
  panel.setConsumeSketches(false);
  panel.rebuild(snapshot, false);
  rows = rowsByPath(panel);
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch1")));
  CHECK(rows.contains(QStringLiteral("Root/Sketches/Sketch3")));
  CHECK(!rows.contains(QStringLiteral("Root/Features")));
}

// An isolated body's marker (mitcad#3604, GitHub mitcad/Mitcad#1213): a
// body row is marked by its exact body uid and occurrence path in the
// isolation, as Isolate from the view's menu, a Browser row or the command
// leaves it; not the same body in another placement, nor a body shown
// through an isolated occurrence. A top-level body, several targets, and a
// target that is also unselectable (both markers, two slots before every
// Classic eye while it is).
void isolatedBodyMarkerTests(const DocumentSnapshot& base) {
  DocumentSnapshot snapshot = base;
  DocumentSnapshot::Occurrence second = snapshot.occurrences.at(0);
  second.uid = QStringLiteral("O2");
  second.name = QStringLiteral("Bracket:2");
  second.path = QStringLiteral("O2");
  snapshot.occurrences.append(second);
  SelectionItem block;
  block.kind = SelectKind::Body;
  block.owner = QStringLiteral("F2.b0");
  block.occurrence = QStringLiteral("O1");
  SelectionItem glass;
  glass.kind = SelectKind::Body;
  glass.owner = QStringLiteral("F1.b0");
  SelectionItem bracket;
  bracket.kind = SelectKind::Component;
  bracket.occurrence = QStringLiteral("O1");

  // The matching itself.
  CHECK(DocumentSnapshot::isolationTargetsBody({block}, QStringLiteral("F2.b0"), QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::isolationTargetsBody({block}, QStringLiteral("F2.b0"), QStringLiteral("O2")));
  CHECK(!DocumentSnapshot::isolationTargetsBody({block}, QStringLiteral("F2.b0"), QString()));
  CHECK(!DocumentSnapshot::isolationTargetsBody({block}, QStringLiteral("F1.b0"), QStringLiteral("O1")));
  CHECK(DocumentSnapshot::isolationTargetsBody({glass}, QStringLiteral("F1.b0"), QString()));
  CHECK(!DocumentSnapshot::isolationTargetsBody({bracket}, QStringLiteral("F2.b0"), QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::isolationTargetsBody({bracket}, QString(), QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::isolationTargetsBody(Selection(), QStringLiteral("F1.b0"), QString()));
  // A body isolated is no occurrence isolated.
  CHECK(!DocumentSnapshot::isolationTargets({block}, QStringLiteral("O1")));

  // The marker slots: none, one while anything is isolated or unselectable,
  // two while an isolated item is also unselectable.
  CHECK(DocumentSnapshot::markerSlots(Selection(), Selection()) == 0);
  CHECK(DocumentSnapshot::markerSlots({block}, Selection()) == 1);
  CHECK(DocumentSnapshot::markerSlots(Selection(), {glass}) == 1);
  CHECK(DocumentSnapshot::markerSlots({block}, {glass}) == 1);
  CHECK(DocumentSnapshot::markerSlots({block, glass}, {glass}) == 2);
  SelectionItem otherBlock = block;
  otherBlock.occurrence = QStringLiteral("O2");
  CHECK(DocumentSnapshot::markerSlots({block}, {otherBlock}) == 1);
  CHECK(DocumentSnapshot::markerSlots({bracket}, {bracket}) == 2);

  // The body in one of its two placements, a top-level body: the rows.
  const auto marks = [](const BrowserPanel& panel, const QString& name, const QString& occurrence) {
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.name == name && row.node.occurrence == occurrence) {
        return row.node.isolatedTarget ? 1 : 0;
      }
    }
    return -1; // no such row
  };
  {
    DocumentSnapshot one = snapshot;
    one.isolation = {block};
    BrowserPanel panel;
    panel.rebuild(one, false);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O1")) == 1);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O2")) == 0);
    CHECK(marks(panel, QStringLiteral("Bracket:1"), QStringLiteral("O1")) == 0);
    CHECK(marks(panel, QStringLiteral("Bracket:2"), QStringLiteral("O2")) == 0);
    CHECK(marks(panel, QStringLiteral("Glass"), QString()) == 0);
  }
  {
    DocumentSnapshot top = snapshot;
    top.isolation = {glass};
    BrowserPanel panel;
    panel.rebuild(top, false);
    CHECK(marks(panel, QStringLiteral("Glass"), QString()) == 1);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O1")) == 0);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O2")) == 0);
  }
  {
    // Several targets: a body of each placement level and an occurrence.
    DocumentSnapshot several = snapshot;
    SelectionItem other = block;
    other.occurrence = QStringLiteral("O2");
    several.isolation = {glass, other};
    BrowserPanel panel;
    panel.rebuild(several, false);
    CHECK(marks(panel, QStringLiteral("Glass"), QString()) == 1);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O2")) == 1);
    CHECK(marks(panel, QStringLiteral("Block"), QStringLiteral("O1")) == 0);
    CHECK(marks(panel, QStringLiteral("Bracket:2"), QStringLiteral("O2")) == 0);
  }
  {
    // A hidden target keeps its marker.
    DocumentSnapshot hidden = snapshot;
    hidden.isolation = {glass};
    hidden.bodies[QStringLiteral("F1.b0")].visible = false;
    BrowserPanel panel;
    panel.rebuild(hidden, false);
    CHECK(marks(panel, QStringLiteral("Glass"), QString()) == 1);
  }
  {
    // Isolated and not selectable: both markers' slots before the eye on
    // every Classic eye row, the eyes in line; the marker and the
    // selectability cue both kept.
    DocumentSnapshot both = snapshot;
    both.isolation = {glass};
    both.unselectable = {glass};
    BrowserPanel panel;
    panel.rebuild(both, false);
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.name == QStringLiteral("Glass")) {
        CHECK(row.node.isolatedTarget);
        CHECK(row.node.unselectable);
      }
    }
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      const int twoSlots = 4 * 16 + 3 * 4;
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).decoration == twoSlots);
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Bracket:1"))).decoration == twoSlots);
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Block"))).decoration == twoSlots);
    }
    // Unisolated: one slot again for the unselectable marker alone.
    both.isolation.clear();
    panel.rebuild(both, false);
    if (tree != nullptr) {
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).decoration == 3 * 16 + 2 * 4);
    }
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.name == QStringLiteral("Glass")) {
        CHECK(!row.node.isolatedTarget);
        CHECK(row.node.unselectable);
      }
    }
  }
}

// Isolate (mitcad#1700): the eyes show what the view shows. Bracket:1
// shown and isolated, Glass in the root left out: Glass's eye and its
// Bodies folder's are the dimmed closed eye (only the isolation hides them),
// Bracket:1 and its Block keep the open eye. Glass hidden by its own light
// bulb as well: the plain closed eye. A body isolated inside Bracket:1:
// Bracket:1 holds it and keeps its eye.
void isolationEyeTests() {
  DocumentSnapshot snapshot = design();
  snapshot.occurrences[0].visible = true;
  snapshot.bodies[QStringLiteral("F1.b0")].transparent = false;
  SelectionItem isolated;
  isolated.kind = SelectKind::Component;
  isolated.occurrence = QStringLiteral("O1");
  snapshot.isolation << isolated;

  CHECK(!DocumentSnapshot::isolationShows(snapshot.isolation, QStringLiteral("F1.b0"), QString()));
  CHECK(DocumentSnapshot::isolationShows(snapshot.isolation, QStringLiteral("F2.b0"), QStringLiteral("O1")));
  CHECK(DocumentSnapshot::isolationShows(snapshot.isolation, QStringLiteral("F2.b0"), QStringLiteral("O1/O2")));
  CHECK(!DocumentSnapshot::isolationShows(snapshot.isolation, QStringLiteral("F2.b0"), QStringLiteral("O10")));
  CHECK(DocumentSnapshot::isolationReaches(snapshot.isolation, QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::isolationReaches(snapshot.isolation, QStringLiteral("O2")));
  CHECK(DocumentSnapshot::isolationShows(Selection(), QStringLiteral("F1.b0"), QString()));
  // The isolated marker (mitcad#3243): the occurrence isolated itself only,
  // by its path; not one inside it, beside it or the root.
  CHECK(DocumentSnapshot::isolationTargets(snapshot.isolation, QStringLiteral("O1")));
  CHECK(!DocumentSnapshot::isolationTargets(snapshot.isolation, QStringLiteral("O1/O2")));
  CHECK(!DocumentSnapshot::isolationTargets(snapshot.isolation, QStringLiteral("O10")));
  CHECK(!DocumentSnapshot::isolationTargets(snapshot.isolation, QString()));
  CHECK(!DocumentSnapshot::isolationTargets(Selection(), QStringLiteral("O1")));

  {
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    const QColor plain = tree->palette().color(QPalette::Text);
    const Look glass = look(tree, rowNamed(tree, QStringLiteral("Glass")));
    CHECK(glass.bulb == QStringLiteral("eye-isolated"));
    CHECK(glass.text != plain);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Bracket:1"))).bulb == QStringLiteral("eye"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Block"))).bulb == QStringLiteral("eye"));
    // The root's Bodies folder is the first row named Bodies.
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Bodies"))).bulb == QStringLiteral("eye-isolated"));
    // Other presentations get the eye as shown (the AppKit rows).
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.name == QStringLiteral("Glass")) {
        CHECK(row.node.isolatedOut);
        CHECK(row.node.visible);
        CHECK(!row.eyeOn);
        CHECK(!row.node.isolatedTarget);
      } else if (row.node.name == QStringLiteral("Bracket:1")) {
        CHECK(row.node.isolatedTarget); // mitcad#3243
      } else if (row.node.name == QStringLiteral("Block")) {
        CHECK(!row.node.isolatedOut);
        CHECK(row.eyeOn);
        // Shown through its isolated occurrence: no marker (mitcad#3604).
        CHECK(!row.node.isolatedTarget);
      }
    }
    // One marker slot before every Classic eye while anything is isolated
    // (mitcad#3243), marked or not: 16 px icons, 4 px gaps.
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Bracket:1"))).decoration == 3 * 16 + 2 * 4);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).decoration == 3 * 16 + 2 * 4);
  }

  {
    DocumentSnapshot hidden = snapshot;
    hidden.bodies[QStringLiteral("F1.b0")].visible = false;
    BrowserPanel panel;
    panel.rebuild(hidden, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).bulb == QStringLiteral("eye-off"));
    }
  }

  {
    DocumentSnapshot inner = snapshot;
    SelectionItem block;
    block.kind = SelectKind::Body;
    block.owner = QStringLiteral("F2.b0");
    block.occurrence = QStringLiteral("O1");
    inner.isolation = {block};
    CHECK(DocumentSnapshot::isolationReaches(inner.isolation, QStringLiteral("O1")));
    CHECK(!DocumentSnapshot::isolationShows(inner.isolation, QStringLiteral("F1.b0"), QString()));
    BrowserPanel panel;
    panel.rebuild(inner, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Bracket:1"))).bulb == QStringLiteral("eye"));
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Block"))).bulb == QStringLiteral("eye"));
      CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).bulb == QStringLiteral("eye-isolated"));
    }
    // Shown through the body isolated in it: no marker (mitcad#3243). The
    // body isolated itself has one (mitcad#3604), Glass beside it none.
    bool blockFound = false;
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.name == QStringLiteral("Bracket:1")) {
        CHECK(!row.node.isolatedTarget);
      } else if (row.node.name == QStringLiteral("Block")) {
        blockFound = true;
        CHECK(row.node.isolatedTarget);
      } else if (row.node.name == QStringLiteral("Glass")) {
        CHECK(!row.node.isolatedTarget);
      }
    }
    CHECK(blockFound);
  }

  isolatedBodyMarkerTests(snapshot);
}

// The folders' own eyes (mitcad#1771): the root's Sketches and Bodies
// folders hidden. Their eyes are closed; the rows in them are greyed with
// their own eyes as they are: Sketch1 and Sketch3 open, Sketch2 closed,
// the bodies open. Shown again, the rows that are on are not greyed.
void folderEyeTests() {
  DocumentSnapshot snapshot = usedSketchesDesign();
  snapshot.featureShown.insert(QStringLiteral("F1"), true);
  snapshot.featureShown.insert(QStringLiteral("F4"), false);
  snapshot.featureShown.insert(QStringLiteral("F5"), true);
  snapshot.hiddenFolders.insert(QStringLiteral("C0"),
                                {DocumentSnapshot::Folder::Bodies, DocumentSnapshot::Folder::Sketches});
  CHECK(!snapshot.folderShown(QStringLiteral("C0"), DocumentSnapshot::Folder::Sketches));
  CHECK(snapshot.folderShown(QStringLiteral("C0"), DocumentSnapshot::Folder::Construction));
  CHECK(snapshot.folderShown(QStringLiteral("C1"), DocumentSnapshot::Folder::Sketches));
  CHECK(snapshot.kindHidden(QStringLiteral("F1")));
  CHECK(!snapshot.isDrawn(QStringLiteral("F1")));
  CHECK(!snapshot.kindHidden(QStringLiteral("F2"))); // an extrude has no folder eye
  CHECK(DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Construction) == QStringLiteral("construction"));
  {
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    const QColor plain = tree->palette().color(QPalette::Text);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketches"))).bulb == QStringLiteral("eye-off"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Bodies"))).bulb == QStringLiteral("eye-off"));
    const Look sketch1 = look(tree, rowNamed(tree, QStringLiteral("Sketch1")));
    CHECK(sketch1.bulb == QStringLiteral("eye"));
    CHECK(sketch1.text != plain);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketch2"))).bulb == QStringLiteral("eye-off"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketch3"))).bulb == QStringLiteral("eye"));
    const Look body = look(tree, rowNamed(tree, QStringLiteral("Body F2.b0")));
    CHECK(body.bulb == QStringLiteral("eye"));
    CHECK(body.text != plain);
  }
  {
    snapshot.hiddenFolders.clear();
    CHECK(snapshot.isDrawn(QStringLiteral("F1")));
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    const QColor plain = tree->palette().color(QPalette::Text);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketches"))).bulb == QStringLiteral("eye"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketch1"))).text == plain);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Sketch2"))).bulb == QStringLiteral("eye-off"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Body F2.b0"))).text == plain);
  }
}

// The root's Annotations folder's eye (mitcad#2041), as the Bodies
// folder's: open while the folder is shown, the row plain while one
// annotation is drawn; closed and greyed while the folder is hidden; open
// and greyed while every annotation is hidden by its own light bulb.
void annotationsFolderEyeTests() {
  DocumentSnapshot snapshot = usedSketchesDesign();
  snapshot.measurements = QJsonArray{
      QJsonObject{{QStringLiteral("name"), QStringLiteral("Offset1")}, {QStringLiteral("visible"), true}},
      QJsonObject{{QStringLiteral("name"), QStringLiteral("Offset2")}, {QStringLiteral("visible"), false}},
  };
  CHECK(snapshot.annotationsShown());
  CHECK(DocumentSnapshot::folderKey(DocumentSnapshot::Folder::Annotations) == QStringLiteral("annotations"));
  const auto annotationsRow = [](const DocumentSnapshot& shown, const auto& checkLook) {
    BrowserPanel panel;
    panel.rebuild(shown, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    checkLook(look(tree, rowNamed(tree, QStringLiteral("Annotations"))), tree->palette().color(QPalette::Text));
  };
  annotationsRow(snapshot, [](const Look& row, const QColor& plain) {
    CHECK(row.bulb == QStringLiteral("eye"));
    CHECK(row.text == plain);
  });
  snapshot.hiddenFolders.insert(QStringLiteral("C0"), {DocumentSnapshot::Folder::Annotations});
  CHECK(!snapshot.annotationsShown());
  CHECK(snapshot.folderShown(QStringLiteral("C0"), DocumentSnapshot::Folder::Bodies));
  annotationsRow(snapshot, [](const Look& row, const QColor& plain) {
    CHECK(row.bulb == QStringLiteral("eye-off"));
    CHECK(row.text != plain);
  });
  snapshot.hiddenFolders.clear();
  snapshot.measurements = QJsonArray{
      QJsonObject{{QStringLiteral("name"), QStringLiteral("Offset2")}, {QStringLiteral("visible"), false}},
  };
  annotationsRow(snapshot, [](const Look& row, const QColor& plain) {
    CHECK(row.bulb == QStringLiteral("eye"));
    CHECK(row.text != plain);
  });
}

// Folders of a component's occurrences and of its Bodies folder
// (mitcad#2103): Rail:1 (O1) and Panel:1 (O3) in the root's folder Frame,
// Post:1 (O2) in none; the root's bodies Pane (F1.b0) and Sash (F3.b0) in
// the Bodies folder's Glass, Base (F2.b0) in none. The folders come before
// the rows in no folder, each with its rows in the model's order, closed
// when they first show; a folder's eye is on while a row in it is shown and
// its row greyed while none is.
DocumentSnapshot foldersDesign() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root =
      component(QStringLiteral("C0"), QStringLiteral("Root"), QStringLiteral("F1.b0"));
  root.bodies << QStringLiteral("F2.b0") << QStringLiteral("F3.b0");
  snapshot.components.append(root);
  const char* const bodies[][3] = {{"F1.b0", "Pane", "Glass"}, {"F2.b0", "Base", ""}, {"F3.b0", "Sash", "Glass"}};
  for (const auto& entry : bodies) {
    DocumentSnapshot::Body made =
        body(QString::fromLatin1(entry[0]), QString::fromLatin1(entry[1]), QStringLiteral("C0"), false);
    made.folder = QString::fromLatin1(entry[2]);
    snapshot.bodies.insert(made.uid, made);
  }
  const char* const occurrences[][4] = {
      {"O1", "Rail:1", "C1", "Frame"}, {"O2", "Post:1", "C2", ""}, {"O3", "Panel:1", "C3", "Frame"}};
  for (const auto& entry : occurrences) {
    DocumentSnapshot::Component placedComponent;
    placedComponent.uid = QString::fromLatin1(entry[2]);
    placedComponent.name = QString::fromLatin1(entry[1]).section(QLatin1Char(':'), 0, 0);
    snapshot.components.append(placedComponent);
    DocumentSnapshot::Occurrence placed;
    placed.uid = QString::fromLatin1(entry[0]);
    placed.path = placed.uid;
    placed.name = QString::fromLatin1(entry[1]);
    placed.component = QString::fromLatin1(entry[2]);
    placed.folder = QString::fromLatin1(entry[3]);
    snapshot.occurrences.append(placed);
  }
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

void foldersTests() {
  DocumentSnapshot snapshot = foldersDesign();
  {
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    // The rows under the root after its own folders, and under Bodies, in
    // the tree's order.
    QStringList components;
    QStringList bodies;
    QHash<QString, BrowserPanel::PresentationRow> rows;
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      rows.insert(row.node.path, row);
      if (row.node.type == BrowserNode::Type::Component || row.node.type == BrowserNode::Type::ComponentFolder) {
        components << row.node.path;
      } else if (row.node.type == BrowserNode::Type::Body || row.node.type == BrowserNode::Type::BodyFolder) {
        bodies << row.node.path;
      }
    }
    CHECK(components == QStringList({QStringLiteral("Root"), QStringLiteral("Root/Frame"),
                                     QStringLiteral("Root/Frame/Rail:1"), QStringLiteral("Root/Frame/Panel:1"),
                                     QStringLiteral("Root/Post:1")}));
    CHECK(bodies == QStringList({QStringLiteral("Root/Bodies/Glass"), QStringLiteral("Root/Bodies/Glass/Pane"),
                                 QStringLiteral("Root/Bodies/Glass/Sash"), QStringLiteral("Root/Bodies/Base")}));
    const BrowserPanel::PresentationRow frame = rows.value(QStringLiteral("Root/Frame"));
    CHECK(frame.node.type == BrowserNode::Type::ComponentFolder);
    CHECK(frame.node.uid == QStringLiteral("Frame") && frame.node.occurrence.isEmpty());
    CHECK(frame.node.component == QStringLiteral("C0"));
    CHECK(!frame.node.item().isValid()); // selecting it selects nothing in the view
    CHECK(!frame.expanded);
    CHECK(frame.eyeOn && frame.tone.isEmpty());
    CHECK(rows.value(QStringLiteral("Root/Frame/Rail:1")).node.folder == QStringLiteral("Frame"));
    const BrowserPanel::PresentationRow glass = rows.value(QStringLiteral("Root/Bodies/Glass"));
    CHECK(glass.node.type == BrowserNode::Type::BodyFolder);
    CHECK(!glass.expanded);
    CHECK(glass.eyeOn);
    CHECK(rows.value(QStringLiteral("Root/Bodies/Glass/Pane")).node.folder == QStringLiteral("Glass"));
    CHECK(rows.value(QStringLiteral("Root/Bodies/Base")).node.folder.isEmpty());
  }
  // Every occurrence and body in them hidden: the folders' eyes off, their
  // rows greyed; Post:1 and Base as they were.
  snapshot.occurrences[0].visible = false;
  snapshot.occurrences[2].visible = false;
  snapshot.bodies[QStringLiteral("F1.b0")].visible = false;
  snapshot.bodies[QStringLiteral("F3.b0")].visible = false;
  {
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    const QColor plain = tree->palette().color(QPalette::Text);
    QHash<QString, BrowserPanel::PresentationRow> rows;
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      rows.insert(row.node.path, row);
    }
    const BrowserPanel::PresentationRow frame = rows.value(QStringLiteral("Root/Frame"));
    CHECK(!frame.eyeOn && frame.tone == QStringLiteral("dimmed"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Frame"))).bulb == QStringLiteral("eye-off"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Frame"))).text != plain);
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Glass"))).bulb == QStringLiteral("eye-off"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Post:1"))).bulb == QStringLiteral("eye"));
    CHECK(look(tree, rowNamed(tree, QStringLiteral("Post:1"))).text == plain);
    CHECK(rows.value(QStringLiteral("Root/Bodies/Base")).eyeOn);
  }
  // One of them shown again: the folder's eye on, its row plain.
  snapshot.occurrences[2].visible = true;
  {
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    bool found = false;
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.path == QStringLiteral("Root/Frame")) {
        found = true;
        CHECK(row.eyeOn && row.tone.isEmpty());
      }
    }
    CHECK(found);
  }
}

// Folders of the Sketches and Construction folders (mitcad#7754): Airfoil
// (F2) and Tip (F4) in the sketches' folder Wing, Outline (F1) in none, the
// plane Rib (F3) in the construction folder Wing; Tip in the construction
// set Guides, whose row lists it alone. A folder's eye is off and its row
// greyed while nothing it lists is shown.
void featureFoldersTests() {
  DocumentSnapshot snapshot;
  snapshot.components.append(component(QStringLiteral("C0"), QStringLiteral("Root"), QString()));
  snapshot.components.first().bodies.clear();
  snapshot.activeComponent = QStringLiteral("C0");
  const char* const features[][4] = {{"F1", "Outline", "sketch", ""},
                                     {"F2", "Airfoil", "sketch", "Wing"},
                                     {"F3", "Rib", "construction_plane", "Wing"},
                                     {"F4", "Tip", "sketch", "Wing"}};
  for (const auto& entry : features) {
    DocumentSnapshot::Feature made;
    made.uid = QString::fromLatin1(entry[0]);
    made.name = QString::fromLatin1(entry[1]);
    made.type = QString::fromLatin1(entry[2]);
    made.folder = QString::fromLatin1(entry[3]);
    made.component = QStringLiteral("C0");
    made.status = QStringLiteral("ok");
    made.index = static_cast<int>(snapshot.features.size());
    snapshot.featureShown.insert(made.uid, made.uid != QStringLiteral("F2"));
    snapshot.featureIndex.insert(made.uid, snapshot.features.size());
    snapshot.features.append(made);
  }
  snapshot.constructionSets = QJsonArray{QJsonObject{
      {QStringLiteral("name"), QStringLiteral("Guides")},
      {QStringLiteral("component"), QStringLiteral("C0")},
      {QStringLiteral("active"), false},
      {QStringLiteral("members"), QJsonArray{QJsonObject{{QStringLiteral("feature"), QStringLiteral("F4")},
                                                         {QStringLiteral("name"), QStringLiteral("Tip")}}}}}};
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  QStringList paths;
  QHash<QString, BrowserPanel::PresentationRow> rows;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    rows.insert(row.node.path, row);
    if (row.node.type == BrowserNode::Type::Sketch || row.node.type == BrowserNode::Type::Datum ||
        row.node.type == BrowserNode::Type::SketchFolder || row.node.type == BrowserNode::Type::ConstructionFolder) {
      paths << row.node.path;
    }
  }
  CHECK(paths == QStringList({QStringLiteral("Root/Guides/Tip"), QStringLiteral("Root/Sketches/Wing"),
                              QStringLiteral("Root/Sketches/Wing/Airfoil"), QStringLiteral("Root/Sketches/Outline"),
                              QStringLiteral("Root/Construction/Wing"), QStringLiteral("Root/Construction/Wing/Rib")}));
  // Airfoil is hidden, and Tip, shown, is not listed in the folder.
  const BrowserPanel::PresentationRow sketches = rows.value(QStringLiteral("Root/Sketches/Wing"));
  CHECK(!sketches.eyeOn && sketches.tone == QStringLiteral("dimmed") && !sketches.expanded);
  const BrowserPanel::PresentationRow planes = rows.value(QStringLiteral("Root/Construction/Wing"));
  CHECK(planes.eyeOn && planes.tone.isEmpty());
}

// The rows in the model's order of the occurrences (mitcad#2104): after a
// reorder, Panel:1 before Rail:1 in Frame and Post:1 after them; Frame
// keeps its place before the rows in no folder.
void reorderedRowsTests() {
  DocumentSnapshot snapshot = foldersDesign();
  std::swap(snapshot.occurrences[0], snapshot.occurrences[2]); // Panel:1, Post:1, Rail:1
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  QStringList components;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.type == BrowserNode::Type::Component || row.node.type == BrowserNode::Type::ComponentFolder) {
      components << row.node.path;
    }
  }
  CHECK(components == QStringList({QStringLiteral("Root"), QStringLiteral("Root/Frame"),
                                   QStringLiteral("Root/Frame/Panel:1"), QStringLiteral("Root/Frame/Rail:1"),
                                   QStringLiteral("Root/Post:1")}));

  // The folders in the order given to them (mitcad#8211), of every list;
  // what is in them as it was.
  snapshot = foldersDesign();
  snapshot.occurrences[1].folder = QStringLiteral("Posts");
  snapshot.bodies[QStringLiteral("F2.b0")].folder = QStringLiteral("Bases");
  snapshot.components.first().folderOrder = {
      {QStringLiteral("components"), {QStringLiteral("Posts"), QStringLiteral("Frame")}},
      {QStringLiteral("bodies"), {QStringLiteral("Bases")}},
      {QStringLiteral("sketches"), {QStringLiteral("Tail")}},
      {QStringLiteral("construction"), {QStringLiteral("Ribs"), QStringLiteral("Wing")}}};
  const char* const features[][3] = {{"F4", "sketch", "Wing"},
                                     {"F5", "sketch", "Tail"},
                                     {"F6", "construction_plane", "Wing"},
                                     {"F7", "construction_plane", "Ribs"}};
  for (const auto& entry : features) {
    DocumentSnapshot::Feature made;
    made.uid = QString::fromLatin1(entry[0]);
    made.name = made.uid;
    made.type = QString::fromLatin1(entry[1]);
    made.folder = QString::fromLatin1(entry[2]);
    made.component = QStringLiteral("C0");
    made.status = QStringLiteral("ok");
    made.index = static_cast<int>(snapshot.features.size());
    snapshot.featureShown.insert(made.uid, true);
    snapshot.featureIndex.insert(made.uid, snapshot.features.size());
    snapshot.features.append(made);
  }
  BrowserPanel ordered;
  ordered.rebuild(snapshot, false);
  QStringList folders;
  for (const BrowserPanel::PresentationRow& row : ordered.presentationRows()) {
    if (!BrowserPanel::folderList(row.node).isEmpty()) {
      folders << row.node.path;
      if (row.node.uid == QStringLiteral("Frame")) {
        CHECK(ordered.foldersBeside(row.node) == QStringList({QStringLiteral("Posts"), QStringLiteral("Frame")}));
      }
    }
  }
  CHECK(folders == QStringList({QStringLiteral("Root/Bodies/Bases"), QStringLiteral("Root/Bodies/Glass"),
                                QStringLiteral("Root/Sketches/Tail"), QStringLiteral("Root/Sketches/Wing"),
                                QStringLiteral("Root/Construction/Ribs"), QStringLiteral("Root/Construction/Wing"),
                                QStringLiteral("Root/Posts"), QStringLiteral("Root/Frame")}));
}

// The CNC rows' reasons (mitcad#6495): a failed operation's and a lathe
// setup's lengths in the design's length unit, each joined to it with a
// nonbreaking space (mitcad#6662), without the tail a refusal carries its
// place in.
void camReasonTests() {
  DocumentSnapshot snapshot = design();
  const QString refusal =
      QStringLiteral("The helix into this area cannot be made: the Minimum Ramp Diameter is 12.7 mm, and at most "
                     "6.35 mm fits here. Use a smaller tool or a smaller Minimum Ramp Diameter.\n"
                     "[placed: {\"detail\":\"At work X 10.000\",\"places\":[{\"kind\":"
                     "\"point\",\"at\":[10,0,0]}]}]");
  const QJsonObject adaptive{{QStringLiteral("id"), 1},
                             {QStringLiteral("name"), QStringLiteral("Adaptive 1")},
                             {QStringLiteral("state"), QStringLiteral("failed")},
                             {QStringLiteral("error"), refusal}};
  // A drill larger than its holes (mitcad#7220): under the state.
  const QJsonObject drill{
      {QStringLiteral("id"), 2},
      {QStringLiteral("name"), QStringLiteral("Drill 1")},
      {QStringLiteral("state"), QStringLiteral("up_to_date")},
      {QStringLiteral("warning"), QStringLiteral("Drill 1: the Ø19.5 drill is over the tap drill Ø17.473 of its 1/2-14 "
                                                 "NPT holes: the thread would be shallow.")}};
  snapshot.camSetups.append(QJsonObject{{QStringLiteral("id"), 1},
                                        {QStringLiteral("name"), QStringLiteral("Mill")},
                                        {QStringLiteral("operations"), QJsonArray{adaptive, drill}}});
  snapshot.camSetups.append(
      QJsonObject{{QStringLiteral("id"), 2},
                  {QStringLiteral("name"), QStringLiteral("Turn")},
                  {QStringLiteral("error"), QStringLiteral("The bar (38.1 mm) is thinner than the part (40 mm).")},
                  {QStringLiteral("operations"), QJsonArray()}});
  const auto tip = [&snapshot](const char* unit, const char* row) {
    snapshot.lengthUnit = QString::fromLatin1(unit);
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    const auto* tree = panel.findChild<QTreeWidget*>();
    return tree != nullptr ? rowNamed(tree, QString::fromLatin1(row)).data(Qt::ToolTipRole).toString() : QString();
  };
  CHECK(tip("in", "Adaptive 1")
            .endsWith(QStringLiteral("the Minimum Ramp Diameter is 0.5\u00a0in, and at most 0.25\u00a0in fits here. "
                                 "Use a smaller tool or a smaller Minimum Ramp Diameter.")));
  CHECK(tip("mm", "Adaptive 1")
            .endsWith(QStringLiteral("the Minimum Ramp Diameter is 12.7\u00a0mm, and at most 6.35\u00a0mm fits here. "
                                 "Use a smaller tool or a smaller Minimum Ramp Diameter.")));
  CHECK(tip("mm", "Drill 1") ==
        QStringLiteral("Drill 1: toolpath up to date\nDrill 1: the Ø19.5 drill is over the tap drill Ø17.473 of its "
                       "1/2-14 NPT holes: the thread would be shallow."));
  CHECK(tip("in", "Drill 1")
            .endsWith(QStringLiteral("the Ø0.7677 drill is over the tap drill Ø0.6879 of its 1/2-14 NPT holes: the "
                                     "thread would be shallow.")));
  CHECK(tip("in", "Turn") == QStringLiteral("Turn: The bar (1.5\u00a0in) is thinner than the part (1.5748\u00a0in)."));
  CHECK(tip("mm", "Turn") == QStringLiteral("Turn: The bar (38.1\u00a0mm) is thinner than the part (40\u00a0mm)."));
}

} // namespace

// A component's origins hidden for it alone (mitcad#3997: a library
// component's mount frames): its joint origin's row shows its eye off and
// greyed though its own light bulb is on; shown again, the eye is open.
void originsFolderEyeTests() {
  DocumentSnapshot snapshot = design();
  snapshot.occurrences[0].visible = true;
  DocumentSnapshot::Feature frame =
      timelineFeature(QStringLiteral("F3"), QStringLiteral("mount:LeftEdge"), QStringLiteral("joint_origin"), 0);
  frame.component = QStringLiteral("C1");
  snapshot.features.append(frame);
  snapshot.marker = 1;
  snapshot.featureShown.insert(QStringLiteral("F3"), true);
  for (const bool hidden : {true, false}) {
    snapshot.hiddenFolders.clear();
    if (hidden) {
      snapshot.hiddenFolders.insert(QStringLiteral("C1"), {DocumentSnapshot::Folder::Origins});
    }
    CHECK(snapshot.kindHidden(QStringLiteral("F3")) == hidden);
    BrowserPanel panel;
    panel.rebuild(snapshot, false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      return;
    }
    const QModelIndex row = rowNamed(tree, QStringLiteral("LeftEdge")); // in words (mitcad#7050)
    CHECK(row.isValid());
    if (row.isValid()) {
      CHECK(look(tree, row).bulb == (hidden ? QStringLiteral("eye-off") : QStringLiteral("eye")));
    }
  }
}

int browserRolesTests() {
  rowLookTests();
  usedSketchesTests();
  isolationEyeTests();
  folderEyeTests();
  annotationsFolderEyeTests();
  originsFolderEyeTests();
  foldersTests();
  featureFoldersTests();
  reorderedRowsTests();
  camReasonTests();
  return failures;
}
MITCAD_UNIT_TEST(browserRolesTests);
