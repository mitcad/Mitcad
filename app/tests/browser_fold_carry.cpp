// SPDX-License-Identifier: MIT
// The Browser's fold states that follow a component's rows to a new place.
// Moved to another parent (mitcad#3632, GitHub mitcad/Mitcad#1229): Move
// to Component… and a drag both rebuild the Browser with the occurrence at
// a new path, so the pairing of gone and new paths (movedOccurrences: one
// move, the occurrences inside it, a component placed twice, several moved
// at once, a new occurrence, a uid of another component), the re-keyed
// states (moveFoldKeys) and a BrowserPanel rebuilt from snapshots: a
// folded row stays folded at its new place, a partly open branch keeps
// each row's state (a nested component, a folder of its occurrences, its
// Bodies folders), Undo and Redo bring them back, the other placement of
// a component placed twice keeps its own states, a refused move (the same
// snapshot again) changes nothing, and the AppKit presentation's rows
// (presentationRows) show the same states. Pasted (mitcad#3665, GitHub
// mitcad/Mitcad#1256): Paste's copy (the same component, its rows' uids
// kept), Paste New's (new components with new uids and names) and a copy
// of bodies only open and fold as the copied component's rows did, rows
// the source has not keep their defaults, the source and the other rows
// keep theirs, a refused paste carries nothing, and a copy whose rows were
// built before the paste named it takes the states at once. Inserted
// (mitcad#5418, foldInserted): an inserted component's rows come in folded,
// the rows above them open, for one and for several designs.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>
#include <functional>

#include <QCoreApplication>
#include <QHash>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_fold_carry.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

using Ids = QVector<QPair<QString, QString>>;

QPair<QString, QString> id(const char* path, const char* uid, const char* component) {
  return {QString::fromLatin1(path), QString::fromLatin1(uid) + QLatin1Char('|') + QString::fromLatin1(component)};
}

void pairing() {
  // One occurrence moved from Holder:1 (O1) into Cradle:1 (O2), with the
  // occurrence inside it.
  {
    const Ids before{id("O1", "O1", "C1"), id("O1/O3", "O3", "C3"), id("O1/O3/O4", "O4", "C4"), id("O2", "O2", "C2")};
    const Ids after{id("O1", "O1", "C1"), id("O2", "O2", "C2"), id("O2/O3", "O3", "C3"), id("O2/O3/O4", "O4", "C4")};
    const QHash<QString, QString> moved = BrowserPanel::movedOccurrences(before, after);
    CHECK(moved.size() == 2);
    CHECK(moved.value(QStringLiteral("O1/O3")) == QStringLiteral("O2/O3"));
    CHECK(moved.value(QStringLiteral("O1/O3/O4")) == QStringLiteral("O2/O3/O4"));
    // Undo: back again.
    const QHash<QString, QString> back = BrowserPanel::movedOccurrences(after, before);
    CHECK(back.value(QStringLiteral("O2/O3")) == QStringLiteral("O1/O3"));
    CHECK(back.value(QStringLiteral("O2/O3/O4")) == QStringLiteral("O1/O3/O4"));
  }
  // A component placed twice (O1 and O5) whose O3 moves into its O2: each
  // placement's O3 to its own new path.
  {
    const Ids before{id("O1", "O1", "C1"), id("O1/O2", "O2", "C2"), id("O1/O3", "O3", "C3"),
                     id("O5", "O5", "C1"), id("O5/O2", "O2", "C2"), id("O5/O3", "O3", "C3")};
    const Ids after{id("O1", "O1", "C1"), id("O1/O2", "O2", "C2"), id("O1/O2/O3", "O3", "C3"),
                    id("O5", "O5", "C1"), id("O5/O2", "O2", "C2"), id("O5/O2/O3", "O3", "C3")};
    const QHash<QString, QString> moved = BrowserPanel::movedOccurrences(before, after);
    CHECK(moved.size() == 2);
    CHECK(moved.value(QStringLiteral("O1/O3")) == QStringLiteral("O1/O2/O3"));
    CHECK(moved.value(QStringLiteral("O5/O3")) == QStringLiteral("O5/O2/O3"));
  }
  // Two occurrences moved in one step, into the root.
  {
    const Ids before{id("O1", "O1", "C1"), id("O1/O3", "O3", "C3"), id("O1/O6", "O6", "C3")};
    const Ids after{id("O1", "O1", "C1"), id("O3", "O3", "C3"), id("O6", "O6", "C3")};
    const QHash<QString, QString> moved = BrowserPanel::movedOccurrences(before, after);
    CHECK(moved.size() == 2);
    CHECK(moved.value(QStringLiteral("O1/O3")) == QStringLiteral("O3"));
    CHECK(moved.value(QStringLiteral("O1/O6")) == QStringLiteral("O6"));
  }
  // A new occurrence (a paste) and a deleted one move nothing; the same uid
  // of another component (another linked design's) is not the same one.
  {
    const Ids before{id("O1", "O1", "C1"), id("O1/O3", "O3", "C3"), id("O7", "O7", "C5"), id("O7/O1", "O1", "C8")};
    const Ids after{id("O1", "O1", "C1"), id("O1/O3", "O3", "C3"), id("O9", "O9", "C3"), id("O8", "O8", "C6"),
                    id("O8/O1", "O1", "C9")};
    CHECK(BrowserPanel::movedOccurrences(before, after).isEmpty());
    CHECK(BrowserPanel::movedOccurrences(before, before).isEmpty());
  }
}

void rekeying() {
  QHash<QString, bool> expanded{{QStringLiteral("component@O1/O3"), false},
                                {QStringLiteral("bodies@O1/O3"), true},
                                {QStringLiteral("component-folder:Parts@O1/O3"), false},
                                {QStringLiteral("component@O1/O3/O4"), true},
                                {QStringLiteral("bodies@O1/O3/O4"), false},
                                {QStringLiteral("set-member:Favourites>component@O1/O3"), false},
                                {QStringLiteral("component@O1"), true},
                                {QStringLiteral("component@"), true},
                                {QStringLiteral("settings"), false},
                                // Left at the new path by an earlier visit.
                                {QStringLiteral("bodies@O2/O3/O4"), true},
                                {QStringLiteral("sketches@O2/O3"), false}};
  BrowserPanel::moveFoldKeys(expanded, {{QStringLiteral("O1/O3"), QStringLiteral("O2/O3")},
                                        {QStringLiteral("O1/O3/O4"), QStringLiteral("O2/O3/O4")}});
  const QHash<QString, bool> expected{{QStringLiteral("component@O2/O3"), false},
                                      {QStringLiteral("bodies@O2/O3"), true},
                                      {QStringLiteral("component-folder:Parts@O2/O3"), false},
                                      {QStringLiteral("component@O2/O3/O4"), true},
                                      {QStringLiteral("bodies@O2/O3/O4"), false},
                                      {QStringLiteral("set-member:Favourites>component@O2/O3"), false},
                                      {QStringLiteral("component@O1"), true},
                                      {QStringLiteral("component@"), true},
                                      {QStringLiteral("settings"), false}};
  CHECK(expanded == expected);
}

DocumentSnapshot::Component component(const QString& uid, const QString& name, const QStringList& bodies) {
  DocumentSnapshot::Component made;
  made.uid = uid;
  made.name = name;
  made.bodies = bodies;
  return made;
}

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& name, const QString& path,
                                        const QString& componentUid) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.name = name;
  made.path = path;
  made.component = componentUid;
  made.visible = true;
  return made;
}

void addBody(DocumentSnapshot& snapshot, const QString& uid, const QString& name, const QString& owner) {
  DocumentSnapshot::Body body;
  body.uid = uid;
  body.name = name;
  body.component = owner;
  body.visible = true;
  snapshot.bodies.insert(body.uid, body);
}

// Root (C0); Holder (C1) placed twice in the root (Holder:1 O1, Holder:2
// O5), each with Cradle (C2, Cradle:1 at O1/O2 and O5/O2) and, while
// `inCradle` is false, Bracket (C3, Bracket:1 at O1/O3 and O5/O3; with it,
// inside Cradle, at O1/O2/O3 and O5/O2/O3); Bracket holds Plate (C4,
// Plate:1, O4) in its folder Parts and Pin (C5, Pin:1, O6). Clamp (C7,
// Clamp:1, O8) and Pin:2 (C5, O9) are in the root, or in Group (C6,
// Group:1, O7) with `clampInGroup`. Every component has a body.
DocumentSnapshot design(bool inCradle, bool clampInGroup = false) {
  DocumentSnapshot snapshot;
  const QStringList names{QStringLiteral("Root"),    QStringLiteral("Holder"), QStringLiteral("Cradle"),
                          QStringLiteral("Bracket"), QStringLiteral("Plate"),  QStringLiteral("Pin"),
                          QStringLiteral("Group"),   QStringLiteral("Clamp")};
  for (int index = 0; index < names.size(); ++index) {
    const QString uid = QStringLiteral("C%1").arg(index);
    const QString body = QStringLiteral("F%1.b0").arg(index + 1);
    addBody(snapshot, body, names.at(index) + QStringLiteral(" body"), uid);
    snapshot.components.append(component(uid, names.at(index), {body}));
  }
  const auto bracket = [](const QString& path) {
    DocumentSnapshot::Occurrence made = occurrence(QStringLiteral("O3"), QStringLiteral("Bracket:1"), path,
                                                   QStringLiteral("C3"));
    DocumentSnapshot::Occurrence plate = occurrence(QStringLiteral("O4"), QStringLiteral("Plate:1"),
                                                    path + QStringLiteral("/O4"), QStringLiteral("C4"));
    plate.folder = QStringLiteral("Parts");
    made.children.append(plate);
    made.children.append(
        occurrence(QStringLiteral("O6"), QStringLiteral("Pin:1"), path + QStringLiteral("/O6"), QStringLiteral("C5")));
    return made;
  };
  for (const QString& holderUid : {QStringLiteral("O1"), QStringLiteral("O5")}) {
    DocumentSnapshot::Occurrence holder =
        occurrence(holderUid, holderUid == QStringLiteral("O1") ? QStringLiteral("Holder:1") : QStringLiteral("Holder:2"),
                   holderUid, QStringLiteral("C1"));
    DocumentSnapshot::Occurrence cradle = occurrence(QStringLiteral("O2"), QStringLiteral("Cradle:1"),
                                                     holderUid + QStringLiteral("/O2"), QStringLiteral("C2"));
    if (inCradle) {
      cradle.children.append(bracket(holderUid + QStringLiteral("/O2/O3")));
    }
    holder.children.append(cradle);
    if (!inCradle) {
      holder.children.append(bracket(holderUid + QStringLiteral("/O3")));
    }
    snapshot.occurrences.append(holder);
  }
  DocumentSnapshot::Occurrence group =
      occurrence(QStringLiteral("O7"), QStringLiteral("Group:1"), QStringLiteral("O7"), QStringLiteral("C6"));
  const DocumentSnapshot::Occurrence clamp =
      occurrence(QStringLiteral("O8"), QStringLiteral("Clamp:1"),
                 clampInGroup ? QStringLiteral("O7/O8") : QStringLiteral("O8"), QStringLiteral("C7"));
  const DocumentSnapshot::Occurrence pin =
      occurrence(QStringLiteral("O9"), QStringLiteral("Pin:2"),
                 clampInGroup ? QStringLiteral("O7/O9") : QStringLiteral("O9"), QStringLiteral("C5"));
  if (clampInGroup) {
    group.children.append(clamp);
    group.children.append(pin);
  }
  snapshot.occurrences.append(group);
  if (!clampInGroup) {
    snapshot.occurrences.append(clamp);
    snapshot.occurrences.append(pin);
  }
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

QString pathOf(const QTreeWidgetItem* item) {
  QString path = item->text(0);
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    path = parent->text(0) + QLatin1Char('/') + path;
  }
  return path;
}

QTreeWidgetItem* rowAt(QTreeWidget* tree, const QString& path) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if (pathOf(*it) == path) {
      return *it;
    }
  }
  return nullptr;
}

// A row's state: 1 open, 0 folded, -1 no such row.
int state(QTreeWidget* tree, const QString& path) {
  const QTreeWidgetItem* row = rowAt(tree, path);
  return row == nullptr ? -1 : (row->isExpanded() ? 1 : 0);
}

void setOpen(QTreeWidget* tree, const QString& path, bool open) {
  if (QTreeWidgetItem* row = rowAt(tree, path)) {
    row->setExpanded(open);
  }
  QCoreApplication::processEvents();
}

// The presentation's (AppKit outline's) state of a row by its path.
int presented(const BrowserPanel& panel, const QString& path) {
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.path == path) {
      return row.expanded ? 1 : 0;
    }
  }
  return -1;
}

// The Bracket branch's rows below `at` (a path of Bracket:1's row), with
// the states `folded` and its partly open rows below.
void expectBracket(BrowserPanel& panel, QTreeWidget* tree, const QString& at, int line) {
  const QVector<QPair<QString, int>> rows{
      {at, 0},
      {at + QStringLiteral("/Bodies"), 1},
      {at + QStringLiteral("/Parts"), 1},
      {at + QStringLiteral("/Parts/Plate:1"), 0},
      {at + QStringLiteral("/Parts/Plate:1/Bodies"), 1},
      {at + QStringLiteral("/Pin:1"), 1},
      {at + QStringLiteral("/Pin:1/Bodies"), 0},
  };
  for (const auto& row : rows) {
    if (state(tree, row.first) != row.second || presented(panel, row.first) != row.second) {
      std::fprintf(stderr, "browser_fold_carry.cpp:%d: %s is %d (presented %d), expected %d\n", line,
                   qPrintable(row.first), state(tree, row.first), presented(panel, row.first), row.second);
      ++failures;
    }
  }
}

void moves() {
  BrowserPanel panel;
  panel.resize(360, 900);
  panel.rebuild(design(false), false);
  panel.show();
  QCoreApplication::processEvents();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  // Holder:1's Bracket folded, with a partly open branch below it (rows
  // the user opened or folded and rows at their defaults); its Holder:2
  // placement as it opens.
  const QString one = QStringLiteral("Root/Holder:1/Bracket:1");
  setOpen(tree, one + QStringLiteral("/Parts"), true);
  setOpen(tree, one + QStringLiteral("/Parts/Plate:1"), false);
  setOpen(tree, one + QStringLiteral("/Pin:1/Bodies"), false);
  setOpen(tree, one, false);
  expectBracket(panel, tree, one, __LINE__);
  const QString two = QStringLiteral("Root/Holder:2/Bracket:1");
  CHECK(state(tree, two) == 1);
  CHECK(state(tree, two + QStringLiteral("/Parts")) == 0);
  CHECK(state(tree, two + QStringLiteral("/Parts/Plate:1")) == 1);

  // A refused or cancelled move: the same design again, nothing changes.
  panel.rebuild(design(false), false);
  expectBracket(panel, tree, one, __LINE__);

  // Moved into Cradle (Move to Component… and a drag both rebuild so):
  // the states follow to the new place, in each placement its own.
  panel.rebuild(design(true), false);
  const QString moved = QStringLiteral("Root/Holder:1/Cradle:1/Bracket:1");
  CHECK(state(tree, one) == -1);
  expectBracket(panel, tree, moved, __LINE__);
  const QString movedTwo = QStringLiteral("Root/Holder:2/Cradle:1/Bracket:1");
  CHECK(state(tree, movedTwo) == 1);
  CHECK(state(tree, movedTwo + QStringLiteral("/Parts")) == 0);
  CHECK(state(tree, movedTwo + QStringLiteral("/Parts/Plate:1")) == 1);
  CHECK(state(tree, movedTwo + QStringLiteral("/Pin:1/Bodies")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Holder:1/Cradle:1")) == 1);

  // A change of a row at its new place, then Undo: back where it was with
  // the states it has; Redo: again at the new place.
  setOpen(tree, moved + QStringLiteral("/Pin:1"), false);
  panel.rebuild(design(false), false);
  CHECK(state(tree, one) == 0);
  CHECK(state(tree, one + QStringLiteral("/Pin:1")) == 0);
  CHECK(state(tree, one + QStringLiteral("/Parts/Plate:1")) == 0);
  CHECK(state(tree, one + QStringLiteral("/Parts/Plate:1/Bodies")) == 1);
  CHECK(state(tree, two) == 1);
  setOpen(tree, one + QStringLiteral("/Pin:1"), true);
  panel.rebuild(design(true), false);
  expectBracket(panel, tree, moved, __LINE__);
  CHECK(state(tree, movedTwo) == 1);

  // Two components moved in one step (several rows, a rigid group): Clamp
  // folded, Pin:2 open with its Bodies folded, into Group.
  setOpen(tree, QStringLiteral("Root/Clamp:1"), false);
  setOpen(tree, QStringLiteral("Root/Pin:2/Bodies"), false);
  panel.rebuild(design(true, true), false);
  CHECK(state(tree, QStringLiteral("Root/Group:1/Clamp:1")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Group:1/Pin:2")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Group:1/Pin:2/Bodies")) == 0);
  CHECK(presented(panel, QStringLiteral("Root/Group:1/Clamp:1")) == 0);
  // And the next move keeps them too: back out of Group.
  panel.rebuild(design(true, false), false);
  CHECK(state(tree, QStringLiteral("Root/Clamp:1")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Pin:2/Bodies")) == 0);
  // The rows that did not move kept their states.
  expectBracket(panel, tree, moved, __LINE__);
  CHECK(state(tree, QStringLiteral("Root/Group:1")) == 1);

  // The reporter's case: the tree folded by Collapse All, so that every
  // row below the root is remembered as folded, then Bracket moved out of
  // Cradle: folded at its new place, and so is every row below it.
  panel.collapseAll();
  QCoreApplication::processEvents();
  panel.rebuild(design(false), false);
  const QStringList folded{one,
                           one + QStringLiteral("/Bodies"),
                           one + QStringLiteral("/Parts"),
                           one + QStringLiteral("/Parts/Plate:1"),
                           one + QStringLiteral("/Pin:1"),
                           one + QStringLiteral("/Pin:1/Bodies"),
                           two,
                           two + QStringLiteral("/Pin:1")};
  for (const QString& path : folded) {
    if (state(tree, path) != 0 || presented(panel, path) != 0) {
      std::fprintf(stderr, "browser_fold_carry.cpp:%d: %s is %d (presented %d) after Collapse All and a move\n",
                   __LINE__, qPrintable(path), state(tree, path), presented(panel, path));
      ++failures;
    }
  }
}

// A copy of Bracket placed in the root: `uid` with `component`, its rows
// named `bracket`, `plate` and `pin` (with their components), or only its
// body when `plate` is empty (a copy of bodies only).
void addCopy(DocumentSnapshot& snapshot, const QString& uid, const QString& componentUid, const QString& bracket,
             const QString& plateUid, const QString& plateComponent, const QString& plate, const QString& pinUid,
             const QString& pinComponent, const QString& pin) {
  const auto add = [&snapshot](const QString& owner, const QString& name) {
    if (snapshot.component(owner) == nullptr) {
      const QString body = owner + QStringLiteral(".b0");
      addBody(snapshot, body, name + QStringLiteral(" body"), owner);
      snapshot.components.append(component(owner, name, {body}));
    }
  };
  add(componentUid, bracket.section(QLatin1Char(':'), 0, 0));
  DocumentSnapshot::Occurrence copy = occurrence(uid, bracket, uid, componentUid);
  if (!plate.isEmpty()) {
    add(plateComponent, plate.section(QLatin1Char(':'), 0, 0));
    add(pinComponent, pin.section(QLatin1Char(':'), 0, 0));
    DocumentSnapshot::Occurrence plateRow =
        occurrence(plateUid, plate, uid + QLatin1Char('/') + plateUid, plateComponent);
    plateRow.folder = QStringLiteral("Parts");
    copy.children.append(plateRow);
    copy.children.append(occurrence(pinUid, pin, uid + QLatin1Char('/') + pinUid, pinComponent));
  }
  snapshot.occurrences.append(copy);
}

void pastes() {
  BrowserPanel panel;
  panel.resize(360, 900);
  panel.rebuild(design(false), false);
  panel.show();
  QCoreApplication::processEvents();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  // The copied Bracket (Holder:1's, O1/O3): folded, partly open below.
  const QString source = QStringLiteral("Root/Holder:1/Bracket:1");
  setOpen(tree, source + QStringLiteral("/Parts"), true);
  setOpen(tree, source + QStringLiteral("/Parts/Plate:1"), false);
  setOpen(tree, source + QStringLiteral("/Pin:1/Bodies"), false);
  setOpen(tree, source, false);
  setOpen(tree, QStringLiteral("Root/Clamp:1"), false);
  expectBracket(panel, tree, source, __LINE__);

  // Paste: the same component, its rows' uids kept under the new path.
  DocumentSnapshot pasted = design(false);
  addCopy(pasted, QStringLiteral("O10"), QStringLiteral("C3"), QStringLiteral("Bracket:2"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  panel.carryFoldFrom(QStringLiteral("O1/O3"));
  panel.rebuild(pasted, false);
  panel.carryFoldTo(QStringLiteral("O10"));
  expectBracket(panel, tree, QStringLiteral("Root/Bracket:2"), __LINE__);
  expectBracket(panel, tree, source, __LINE__);
  CHECK(state(tree, QStringLiteral("Root/Clamp:1")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Holder:2/Bracket:1")) == 1);
  // Move/Copy's rebuilds keep them, and so does the next change.
  panel.rebuild(pasted, false);
  expectBracket(panel, tree, QStringLiteral("Root/Bracket:2"), __LINE__);

  // Paste New: new components, new uids and new names below the copy.
  DocumentSnapshot pastedNew = pasted;
  addCopy(pastedNew, QStringLiteral("O11"), QStringLiteral("C8"), QStringLiteral("Bracket (1):1"),
          QStringLiteral("O12"), QStringLiteral("C9"), QStringLiteral("Plate (1):1"), QStringLiteral("O13"),
          QStringLiteral("C10"), QStringLiteral("Pin (1):1"));
  panel.carryFoldFrom(QStringLiteral("O1/O3"));
  panel.rebuild(pastedNew, false);
  panel.carryFoldTo(QStringLiteral("O11"));
  const QString fresh = QStringLiteral("Root/Bracket (1):1");
  CHECK(state(tree, fresh) == 0);
  CHECK(state(tree, fresh + QStringLiteral("/Bodies")) == 1);
  CHECK(state(tree, fresh + QStringLiteral("/Parts")) == 1);
  CHECK(state(tree, fresh + QStringLiteral("/Parts/Plate (1):1")) == 0);
  CHECK(state(tree, fresh + QStringLiteral("/Parts/Plate (1):1/Bodies")) == 1);
  CHECK(state(tree, fresh + QStringLiteral("/Pin (1):1")) == 1);
  CHECK(state(tree, fresh + QStringLiteral("/Pin (1):1/Bodies")) == 0);
  CHECK(presented(panel, fresh) == 0);
  expectBracket(panel, tree, QStringLiteral("Root/Bracket:2"), __LINE__);

  // Paste New of a component whose copy has its bodies only: folded as its
  // source, its Bodies open as the source's.
  DocumentSnapshot bodiesOnly = pastedNew;
  addCopy(bodiesOnly, QStringLiteral("O14"), QStringLiteral("C11"), QStringLiteral("Bracket (2):1"), QString(),
          QString(), QString(), QString(), QString(), QString());
  panel.carryFoldFrom(QStringLiteral("O1/O3"));
  panel.rebuild(bodiesOnly, false);
  panel.carryFoldTo(QStringLiteral("O14"));
  CHECK(state(tree, QStringLiteral("Root/Bracket (2):1")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Bracket (2):1/Bodies")) == 1);

  // A refused paste carries nothing: the next new occurrence (an insert)
  // opens with its defaults.
  panel.carryFoldFrom(QStringLiteral("O1/O3"));
  panel.rebuild(bodiesOnly, false);
  panel.carryFoldTo(QString());
  DocumentSnapshot inserted = bodiesOnly;
  addCopy(inserted, QStringLiteral("O15"), QStringLiteral("C3"), QStringLiteral("Bracket:3"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  panel.rebuild(inserted, false);
  CHECK(state(tree, QStringLiteral("Root/Bracket:3")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Bracket:3/Parts")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Bracket:3/Parts/Plate:1")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Bracket:3/Pin:1/Bodies")) == 1);

  // A copy whose rows a rebuild made before the paste named it: the
  // states at once when it is named.
  DocumentSnapshot early = inserted;
  addCopy(early, QStringLiteral("O16"), QStringLiteral("C3"), QStringLiteral("Bracket:4"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  panel.rebuild(early, false);
  CHECK(state(tree, QStringLiteral("Root/Bracket:4")) == 1);
  panel.carryFoldFrom(QStringLiteral("O1/O3"));
  panel.carryFoldTo(QStringLiteral("O16"));
  expectBracket(panel, tree, QStringLiteral("Root/Bracket:4"), __LINE__);
  panel.rebuild(early, false);
  expectBracket(panel, tree, QStringLiteral("Root/Bracket:4"), __LINE__);
  CHECK(state(tree, QStringLiteral("Root/Bracket:3")) == 1);
}

// A component `uid` of Washer (C20, one body) placed under each occurrence
// of `parents` (paths; empty: the root), named `name`.
void addWasher(DocumentSnapshot& snapshot, const QString& uid, const QString& name, const QStringList& parents) {
  if (snapshot.component(QStringLiteral("C20")) == nullptr) {
    addBody(snapshot, QStringLiteral("C20.b0"), QStringLiteral("Washer body"), QStringLiteral("C20"));
    snapshot.components.append(component(QStringLiteral("C20"), QStringLiteral("Washer"), {QStringLiteral("C20.b0")}));
  }
  const std::function<void(QVector<DocumentSnapshot::Occurrence>&)> place =
      [&](QVector<DocumentSnapshot::Occurrence>& level) {
        for (DocumentSnapshot::Occurrence& placed : level) {
          if (parents.contains(placed.path)) {
            placed.children.append(
                occurrence(uid, name, placed.path + QLatin1Char('/') + uid, QStringLiteral("C20")));
          }
          place(placed.children);
        }
      };
  if (parents.contains(QString())) {
    snapshot.occurrences.append(occurrence(uid, name, uid, QStringLiteral("C20")));
  }
  place(snapshot.occurrences);
}

// Bracket's copy at `at` (a row path) folded with every row under it.
void expectFolded(BrowserPanel& panel, QTreeWidget* tree, const QString& at, int line) {
  for (const QString& row : {at, at + QStringLiteral("/Bodies"), at + QStringLiteral("/Parts"),
                             at + QStringLiteral("/Parts/Plate:1"), at + QStringLiteral("/Parts/Plate:1/Bodies"),
                             at + QStringLiteral("/Pin:1"), at + QStringLiteral("/Pin:1/Bodies")}) {
    if (state(tree, row) != 0 || presented(panel, row) != 0) {
      std::fprintf(stderr, "browser_fold_carry.cpp:%d: %s is %d (presented %d), expected folded\n", line,
                   qPrintable(row), state(tree, row), presented(panel, row));
      ++failures;
    }
  }
}

// Inserted components (mitcad#5418): Insert Component and the other
// inserts name the occurrence they added (foldInserted, before the
// rebuild that adds it or after it); its row comes in folded with every
// row under it, the rows above it open; several at once, each placement
// of a component placed twice, the first component of a design without
// any; a row opened afterwards stays open; a uid not added is forgotten;
// an occurrence added without the call (New Component, Paste) keeps its
// defaults.
void inserts() {
  BrowserPanel panel;
  panel.resize(360, 900);
  DocumentSnapshot snapshot = design(false);
  panel.rebuild(snapshot, false);
  panel.show();
  QCoreApplication::processEvents();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  // One design: named before the rebuild, as runModelCommand does.
  addCopy(snapshot, QStringLiteral("O10"), QStringLiteral("C3"), QStringLiteral("Bracket:2"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  panel.foldInserted(QStringLiteral("O10"));
  panel.rebuild(snapshot, false);
  expectFolded(panel, tree, QStringLiteral("Root/Bracket:2"), __LINE__);
  CHECK(state(tree, QStringLiteral("Root")) == 1);
  // The other rows keep theirs.
  CHECK(state(tree, QStringLiteral("Root/Holder:1/Bracket:1")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Holder:1/Bracket:1/Parts/Plate:1")) == 1);
  // The next change keeps the states; a row the user opens stays open.
  panel.rebuild(snapshot, false);
  expectFolded(panel, tree, QStringLiteral("Root/Bracket:2"), __LINE__);
  setOpen(tree, QStringLiteral("Root/Bracket:2"), true);
  panel.rebuild(snapshot, false);
  CHECK(state(tree, QStringLiteral("Root/Bracket:2")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Bracket:2/Pin:1")) == 0);

  // Several designs in one insert (Insert from a Project, a drop of
  // several designs from the Projects panel): each folded.
  addCopy(snapshot, QStringLiteral("O11"), QStringLiteral("C3"), QStringLiteral("Bracket:3"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  addCopy(snapshot, QStringLiteral("O12"), QStringLiteral("C3"), QStringLiteral("Bracket:4"), QStringLiteral("O4"),
          QStringLiteral("C4"), QStringLiteral("Plate:1"), QStringLiteral("O6"), QStringLiteral("C5"),
          QStringLiteral("Pin:1"));
  panel.foldInserted(QStringLiteral("O11"));
  panel.foldInserted(QStringLiteral("O12"));
  panel.rebuild(snapshot, false);
  expectFolded(panel, tree, QStringLiteral("Root/Bracket:3"), __LINE__);
  expectFolded(panel, tree, QStringLiteral("Root/Bracket:4"), __LINE__);
  CHECK(state(tree, QStringLiteral("Root/Bracket:2")) == 1);

  // Into Holder, placed twice, folded by the user: in each placement
  // folded, Holder's rows opened so that it is in sight.
  setOpen(tree, QStringLiteral("Root/Holder:1"), false);
  setOpen(tree, QStringLiteral("Root/Holder:2"), false);
  addWasher(snapshot, QStringLiteral("O20"), QStringLiteral("Washer:1"), {QStringLiteral("O1"), QStringLiteral("O5")});
  panel.foldInserted(QStringLiteral("O20"));
  panel.rebuild(snapshot, false);
  for (const QString& holder : {QStringLiteral("Root/Holder:1"), QStringLiteral("Root/Holder:2")}) {
    CHECK(state(tree, holder) == 1);
    CHECK(state(tree, holder + QStringLiteral("/Washer:1")) == 0);
    CHECK(state(tree, holder + QStringLiteral("/Washer:1/Bodies")) == 0);
    CHECK(presented(panel, holder + QStringLiteral("/Washer:1")) == 0);
  }

  // Named after the rebuild that added it: folded at once.
  addWasher(snapshot, QStringLiteral("O21"), QStringLiteral("Washer:2"), {QString()});
  panel.rebuild(snapshot, false);
  CHECK(state(tree, QStringLiteral("Root/Washer:2")) == 1);
  panel.foldInserted(QStringLiteral("O21"));
  CHECK(state(tree, QStringLiteral("Root/Washer:2")) == 0);
  CHECK(state(tree, QStringLiteral("Root/Washer:2/Bodies")) == 0);

  // A uid the next rebuild that adds occurrences does not add is
  // forgotten; an occurrence added without the call opens as before.
  panel.foldInserted(QStringLiteral("O99"));
  panel.rebuild(snapshot, false); // adds nothing: the uid waits
  addWasher(snapshot, QStringLiteral("O22"), QStringLiteral("Washer:3"), {QString()});
  panel.rebuild(snapshot, false);
  CHECK(state(tree, QStringLiteral("Root/Washer:3")) == 1);
  addWasher(snapshot, QStringLiteral("O99"), QStringLiteral("Washer:4"), {QString()});
  panel.rebuild(snapshot, false);
  CHECK(state(tree, QStringLiteral("Root/Washer:4")) == 1);
  CHECK(state(tree, QStringLiteral("Root/Washer:4/Bodies")) == 1);

  // The first component of a design without any.
  BrowserPanel empty;
  empty.resize(360, 900);
  DocumentSnapshot bare;
  addBody(bare, QStringLiteral("F1.b0"), QStringLiteral("Root body"), QStringLiteral("C0"));
  bare.components.append(component(QStringLiteral("C0"), QStringLiteral("Root"), {QStringLiteral("F1.b0")}));
  bare.activeComponent = QStringLiteral("C0");
  empty.rebuild(bare, false);
  empty.show();
  QCoreApplication::processEvents();
  auto* emptyTree = empty.findChild<QTreeWidget*>();
  CHECK(emptyTree != nullptr);
  if (emptyTree == nullptr) {
    return;
  }
  addWasher(bare, QStringLiteral("O1"), QStringLiteral("Washer:1"), {QString()});
  empty.foldInserted(QStringLiteral("O1"));
  empty.rebuild(bare, false);
  CHECK(state(emptyTree, QStringLiteral("Root")) == 1);
  CHECK(state(emptyTree, QStringLiteral("Root/Washer:1")) == 0);
  CHECK(state(emptyTree, QStringLiteral("Root/Washer:1/Bodies")) == 0);
}

} // namespace

int browserFoldCarryTests() {
  failures = 0;
  pairing();
  rekeying();
  moves();
  pastes();
  inserts();
  return failures;
}
MITCAD_UNIT_TEST(browserFoldCarryTests);
