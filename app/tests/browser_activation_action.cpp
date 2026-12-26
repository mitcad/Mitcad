// SPDX-License-Identifier: MIT
// Component activation action (mitcad#3417, GitHub mitcad/Mitcad#1151):
// the preference (None without a saved choice, each choice saved and read
// back as the next start reads it, an unknown value None, Restore Defaults
// saving None, carried by settings export and import); when a switch of the
// active component applies it (ActivationFollow: an activation from a row
// or a pick, Undo and Redo, not a refused activation, an opened design, a
// change nobody asked for or one to another component); and the folds of a
// BrowserPanel's rows (BrowserPanel::foldForActivation) in the Docked, the
// Floating Card and the Floating Rows layout for every choice: sibling
// components, a target nested under Previous, a switch back to an ancestor,
// the root as Previous and as Target, a component placed twice (the clicked
// occurrence, else its first row in sight, else its first row), a
// component in a folder of its parent's occurrences, a selection set's link
// standing for the component's own row, and the rows outside the affected
// branches kept as they were, also over the next rebuild.
#include "UnitTests.hpp"
#include "browser/ActivationFollow.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/BrowserPreferences.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_activation_action.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using Action = ComponentActivationAction;

const QString kActionKey = QStringLiteral("browser/componentActivationAction");

QVariant savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key);
}

void preferenceTests() {
  // The default: None, nothing saved (an existing installation).
  CHECK(!QSettings().contains(kActionKey));
  CHECK(componentActivationAction() == Action::None);

  // Each choice saved (the next start reads it) and read back, its value
  // round-tripped.
  for (const Action action : {Action::CollapsePreviousCollapseTarget, Action::CollapsePreviousExpandTarget,
                              Action::CollapseTarget, Action::ExpandTarget, Action::None}) {
    CHECK(componentActivationActionFromId(componentActivationActionId(action)) == action);
    setComponentActivationAction(action);
    CHECK(savedValue(kActionKey).toString() == componentActivationActionId(action));
    CHECK(componentActivationAction() == action);
  }
  CHECK(componentActivationActionId(Action::CollapsePreviousExpandTarget) ==
        QStringLiteral("collapse-previous-expand-target"));
  CHECK(!setComponentActivationAction(Action::None)); // no change
  CHECK(setComponentActivationAction(Action::ExpandTarget));

  // An unknown value reads as None.
  QSettings().setValue(kActionKey, QStringLiteral("fold-everything"));
  CHECK(componentActivationAction() == Action::None);

  // None saved over no choice (Restore Defaults on fresh settings).
  QSettings().remove(kActionKey);
  setComponentActivationAction(Action::None);
  CHECK(QSettings().contains(kActionKey));
  QSettings().remove(kActionKey);

  // What each choice does to each side.
  CHECK(!activationCollapsesPrevious(Action::None) && !activationCollapsesTarget(Action::None) &&
        !activationExpandsTarget(Action::None));
  CHECK(activationCollapsesPrevious(Action::CollapsePreviousCollapseTarget) &&
        activationCollapsesTarget(Action::CollapsePreviousCollapseTarget));
  CHECK(activationCollapsesPrevious(Action::CollapsePreviousExpandTarget) &&
        activationExpandsTarget(Action::CollapsePreviousExpandTarget));
  CHECK(!activationCollapsesPrevious(Action::CollapseTarget) && activationCollapsesTarget(Action::CollapseTarget));
  CHECK(!activationCollapsesPrevious(Action::ExpandTarget) && activationExpandsTarget(Action::ExpandTarget));

  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(kActionKey) == QStringLiteral("preferences"));
}

void followTests() {
  // Nothing asked for: a change of the active component (New Component, a
  // deletion, an opened design's) applies nothing.
  {
    ActivationFollow follow;
    CHECK(!follow.switched(QStringLiteral("C1")).apply);
  }
  // A Browser row's activation: applied once, from the clicked occurrence;
  // Previous's at the next switch is the one this switch went to.
  {
    ActivationFollow follow;
    follow.expect(QStringLiteral("C1"), QStringLiteral("O2"));
    const ActivationFollow::Switch first = follow.switched(QStringLiteral("C1"));
    CHECK(first.apply);
    CHECK(first.targetOccurrence == QStringLiteral("O2"));
    CHECK(first.previousOccurrence.isEmpty());
    CHECK(!follow.armed());
    follow.shown(QStringLiteral("O2"));
    // A later refresh with another switch nobody asked for: nothing, and
    // the row is not known any more.
    CHECK(!follow.switched(QStringLiteral("C3")).apply);
    CHECK(follow.activeOccurrence().isEmpty());
    // A pick's activation: Previous's row unknown, Target's the picked one.
    follow.expect(QStringLiteral("C2"), QStringLiteral("O1/O11"));
    const ActivationFollow::Switch picked = follow.switched(QStringLiteral("C2"));
    CHECK(picked.apply && picked.targetOccurrence == QStringLiteral("O1/O11"));
    follow.shown(picked.targetOccurrence);
    // The next one: Previous's row is the picked one.
    follow.expect(QStringLiteral("C0"), QString());
    const ActivationFollow::Switch back = follow.switched(QStringLiteral("C0"));
    CHECK(back.apply && back.previousOccurrence == QStringLiteral("O1/O11"));
  }
  // A refused activation: dropped, the next change applies nothing.
  {
    ActivationFollow follow;
    follow.expect(QStringLiteral("C1"), QStringLiteral("O1"));
    follow.drop();
    CHECK(!follow.switched(QStringLiteral("C1")).apply);
  }
  // Asked for one component, another one shown (an unrelated change in
  // between): nothing, still armed for the one asked for.
  {
    ActivationFollow follow;
    follow.expect(QStringLiteral("C1"), QStringLiteral("O1"));
    CHECK(!follow.switched(QStringLiteral("C3")).apply);
    CHECK(follow.armed());
    CHECK(follow.switched(QStringLiteral("C1")).apply);
  }
  // Undo and Redo: any change of the active component, no row known.
  {
    ActivationFollow follow;
    follow.shown(QStringLiteral("O2"));
    follow.expect(QString(), QString());
    const ActivationFollow::Switch undone = follow.switched(QStringLiteral("C3"));
    CHECK(undone.apply);
    CHECK(undone.previousOccurrence == QStringLiteral("O2"));
    CHECK(undone.targetOccurrence.isEmpty());
  }
  // A design opened: what was armed and the row known are forgotten.
  {
    ActivationFollow follow;
    follow.shown(QStringLiteral("O2"));
    follow.expect(QStringLiteral("C1"), QStringLiteral("O1"));
    follow.designOpened();
    CHECK(!follow.armed());
    CHECK(follow.activeOccurrence().isEmpty());
    CHECK(!follow.switched(QStringLiteral("C1")).apply);
  }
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

// Root (C0) with a body; Bracket (C1) placed twice in the root (Bracket:1
// O1, Bracket:2 O2), each with Plate (C2) nested in it (Plate:1, O1/O11 and
// O2/O12); Cover (C3) placed once in the root's folder Parts (O3). Each
// component has a body. The selection set Favourites links the Plate of
// Bracket:2. `active` is the active component.
DocumentSnapshot design(const QString& active) {
  DocumentSnapshot snapshot;
  addBody(snapshot, QStringLiteral("F1.b0"), QStringLiteral("Base"), QStringLiteral("C0"));
  addBody(snapshot, QStringLiteral("F2.b0"), QStringLiteral("Arm"), QStringLiteral("C1"));
  addBody(snapshot, QStringLiteral("F3.b0"), QStringLiteral("Sheet"), QStringLiteral("C2"));
  addBody(snapshot, QStringLiteral("F4.b0"), QStringLiteral("Lid"), QStringLiteral("C3"));
  snapshot.components.append(component(QStringLiteral("C0"), QStringLiteral("Root"), {QStringLiteral("F1.b0")}));
  snapshot.components.append(component(QStringLiteral("C1"), QStringLiteral("Bracket"), {QStringLiteral("F2.b0")}));
  snapshot.components.append(component(QStringLiteral("C2"), QStringLiteral("Plate"), {QStringLiteral("F3.b0")}));
  snapshot.components.append(component(QStringLiteral("C3"), QStringLiteral("Cover"), {QStringLiteral("F4.b0")}));
  for (int i = 1; i <= 2; ++i) {
    const QString bracketUid = QStringLiteral("O%1").arg(i);
    DocumentSnapshot::Occurrence bracket =
        occurrence(bracketUid, QStringLiteral("Bracket:%1").arg(i), bracketUid, QStringLiteral("C1"));
    const QString plateUid = QStringLiteral("O%1").arg(10 + i);
    bracket.children.append(occurrence(plateUid, QStringLiteral("Plate:1"), bracketUid + QLatin1Char('/') + plateUid,
                                       QStringLiteral("C2")));
    snapshot.occurrences.append(bracket);
  }
  DocumentSnapshot::Occurrence cover =
      occurrence(QStringLiteral("O3"), QStringLiteral("Cover:1"), QStringLiteral("O3"), QStringLiteral("C3"));
  cover.folder = QStringLiteral("Parts");
  snapshot.occurrences.append(cover);
  const QJsonObject link{{QStringLiteral("kind"), QStringLiteral("component")},
                         {QStringLiteral("name"), QStringLiteral("Plate:1")},
                         {QStringLiteral("occurrence"), QStringLiteral("O2/O12")},
                         {QStringLiteral("component"), QStringLiteral("C2")},
                         {QStringLiteral("exists"), true},
                         {QStringLiteral("active"), true}};
  snapshot.selectionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                                                  {QStringLiteral("members"), QJsonArray{link}}}};
  snapshot.activeComponent = active;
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

// The rows the checks name, each with a fold control.
const QStringList kRows = {
    QStringLiteral("Root"),
    QStringLiteral("Root/Bodies"),
    QStringLiteral("Root/Bracket:1"),
    QStringLiteral("Root/Bracket:1/Bodies"),
    QStringLiteral("Root/Bracket:1/Plate:1"),
    QStringLiteral("Root/Bracket:1/Plate:1/Bodies"),
    QStringLiteral("Root/Bracket:2"),
    QStringLiteral("Root/Bracket:2/Bodies"),
    QStringLiteral("Root/Bracket:2/Plate:1"),
    QStringLiteral("Root/Bracket:2/Plate:1/Bodies"),
    QStringLiteral("Root/Parts"),
    QStringLiteral("Root/Parts/Cover:1"),
    QStringLiteral("Root/Parts/Cover:1/Bodies"),
};

struct Case {
  BrowserPanel& panel;
  QTreeWidget* tree;
  const char* layout;

  bool open(const QString& path) const {
    const QTreeWidgetItem* row = rowAt(tree, path);
    return row != nullptr && row->isExpanded();
  }
  void setOpen(const QString& path, bool opened) const {
    if (QTreeWidgetItem* row = rowAt(tree, path)) {
      row->setExpanded(opened);
    }
  }
  // Every row open, or every row below the root folded (Collapse All).
  void allOpen() const {
    tree->expandAll();
    QCoreApplication::processEvents();
  }
  void allFolded() const {
    panel.collapseAll();
    QCoreApplication::processEvents();
  }
  QHash<QString, bool> states() const {
    QHash<QString, bool> made;
    for (const QString& path : kRows) {
      made.insert(path, open(path));
    }
    return made;
  }
  // The rows' states as `expected` says (paths opened; every other row of
  // kRows folded), each mismatch printed.
  void expect(const QStringList& opened, int line) const {
    for (const QString& path : kRows) {
      const bool want = opened.contains(path);
      if (open(path) != want) {
        std::fprintf(stderr, "browser_activation_action.cpp:%d: %s: %s is %s, expected %s\n", line, layout,
                     qPrintable(path), open(path) ? "open" : "folded", want ? "open" : "folded");
        ++failures;
      }
    }
  }
};

void panelTests(ChromeStyle style, bool rows, const char* layout) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(360, 720);
    panel.setRowsBackground(rows);
    // Not shown: the folds need no layout and no painting.
    panel.rebuild(design(QStringLiteral("C1")), false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      setChromeStyle(was);
      return;
    }
    const Case at{panel, tree, layout};
    at.allOpen();
    for (const QString& path : kRows) {
      if (rowAt(tree, path) == nullptr) {
        std::fprintf(stderr, "browser_activation_action.cpp: %s: no row %s\n", layout, qPrintable(path));
        ++failures;
        setChromeStyle(was);
        return;
      }
    }
    const QString c0 = QStringLiteral("C0");
    const QString c1 = QStringLiteral("C1");
    const QString c2 = QStringLiteral("C2");
    const QString c3 = QStringLiteral("C3");

    // None: no row changes; Target's occurrence still resolved.
    at.allOpen();
    at.setOpen(QStringLiteral("Root/Bracket:2"), false);
    {
      const QHash<QString, bool> before = at.states();
      CHECK(panel.foldForActivation(Action::None, c1, QStringLiteral("O1"), c3, QStringLiteral("O3")) ==
            QStringLiteral("O3"));
      CHECK(at.states() == before);
    }

    // Siblings, Collapse previous, expand target: Bracket:1 (the occurrence
    // Previous was activated from) folds with its rows; Cover:1 opens with
    // its rows, its folder Parts opened on the way; Bracket:2, the other
    // occurrence of Previous, keeps its state.
    at.allFolded();
    at.setOpen(QStringLiteral("Root/Bracket:1"), true);
    at.setOpen(QStringLiteral("Root/Bracket:1/Bodies"), true);
    at.setOpen(QStringLiteral("Root/Bracket:1/Plate:1"), true);
    at.setOpen(QStringLiteral("Root/Bracket:2"), true);
    CHECK(panel.foldForActivation(Action::CollapsePreviousExpandTarget, c1, QStringLiteral("O1"), c3,
                                  QStringLiteral("O3")) == QStringLiteral("O3"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Parts"),
               QStringLiteral("Root/Parts/Cover:1"), QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);
    // Kept over the next rebuild (as a fold control's states).
    panel.rebuild(design(c3), false);
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Parts"),
               QStringLiteral("Root/Parts/Cover:1"), QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);

    // Siblings, Collapse previous, collapse target: both branches fold; the
    // path to Cover:1 stays open; the rest keeps its state.
    at.allOpen();
    panel.foldForActivation(Action::CollapsePreviousCollapseTarget, c1, QStringLiteral("O1"), c3,
                            QStringLiteral("O3"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bodies"), QStringLiteral("Root/Bracket:2"),
               QStringLiteral("Root/Bracket:2/Bodies"), QStringLiteral("Root/Bracket:2/Plate:1"),
               QStringLiteral("Root/Bracket:2/Plate:1/Bodies"), QStringLiteral("Root/Parts")},
              __LINE__);

    // Collapse target: only the clicked occurrence of Target folds;
    // Previous keeps its rows.
    at.allOpen();
    CHECK(panel.foldForActivation(Action::CollapseTarget, c3, QStringLiteral("O3"), c1, QStringLiteral("O2")) ==
          QStringLiteral("O2"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bodies"), QStringLiteral("Root/Bracket:1"),
               QStringLiteral("Root/Bracket:1/Bodies"), QStringLiteral("Root/Bracket:1/Plate:1"),
               QStringLiteral("Root/Bracket:1/Plate:1/Bodies"), QStringLiteral("Root/Parts"),
               QStringLiteral("Root/Parts/Cover:1"), QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);

    // Expand target: the picked Plate of Bracket:2 opens with its rows, its
    // folded parent opened so that its row is in sight.
    at.allFolded();
    CHECK(panel.foldForActivation(Action::ExpandTarget, c0, QString(), c2, QStringLiteral("O2/O12")) ==
          QStringLiteral("O2/O12"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Bracket:2/Plate:1"),
               QStringLiteral("Root/Bracket:2/Plate:1/Bodies")},
              __LINE__);

    // A target nested under Previous, Collapse previous, collapse target:
    // the rows between them stay open, Previous's other branches fold, the
    // target folds; the other Bracket keeps its rows.
    at.allOpen();
    panel.foldForActivation(Action::CollapsePreviousCollapseTarget, c1, QStringLiteral("O1"), c2,
                            QStringLiteral("O1/O11"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bodies"), QStringLiteral("Root/Bracket:1"),
               QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Bracket:2/Bodies"),
               QStringLiteral("Root/Bracket:2/Plate:1"), QStringLiteral("Root/Bracket:2/Plate:1/Bodies"),
               QStringLiteral("Root/Parts"), QStringLiteral("Root/Parts/Cover:1"),
               QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);
    // ... and Collapse previous, expand target: the target opens.
    at.allFolded();
    at.setOpen(QStringLiteral("Root/Bracket:1"), true);
    at.setOpen(QStringLiteral("Root/Bracket:1/Bodies"), true);
    panel.foldForActivation(Action::CollapsePreviousExpandTarget, c1, QStringLiteral("O1"), c2,
                            QStringLiteral("O1/O11"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:1"), QStringLiteral("Root/Bracket:1/Plate:1"),
               QStringLiteral("Root/Bracket:1/Plate:1/Bodies")},
              __LINE__);

    // Back to an ancestor, Collapse previous, expand target: Bracket:1 opens
    // with its rows but the Plate it holds, which folds with its rows.
    at.allFolded();
    at.setOpen(QStringLiteral("Root/Bracket:1/Plate:1/Bodies"), true);
    at.setOpen(QStringLiteral("Root/Bracket:1/Plate:1"), true);
    panel.foldForActivation(Action::CollapsePreviousExpandTarget, c2, QStringLiteral("O1/O11"), c1,
                            QStringLiteral("O1"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:1"), QStringLiteral("Root/Bracket:1/Bodies")},
              __LINE__);
    // ... and Collapse previous, collapse target: Bracket:1 folds with all
    // its rows.
    at.allOpen();
    panel.foldForActivation(Action::CollapsePreviousCollapseTarget, c2, QStringLiteral("O1/O11"), c1,
                            QStringLiteral("O1"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bodies"), QStringLiteral("Root/Bracket:2"),
               QStringLiteral("Root/Bracket:2/Bodies"), QStringLiteral("Root/Bracket:2/Plate:1"),
               QStringLiteral("Root/Bracket:2/Plate:1/Bodies"), QStringLiteral("Root/Parts"),
               QStringLiteral("Root/Parts/Cover:1"), QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);
    // ... and Expand target: Bracket:1 opens, Plate too (nothing collapses
    // Previous).
    at.allFolded();
    panel.foldForActivation(Action::ExpandTarget, c2, QStringLiteral("O1/O11"), c1, QStringLiteral("O1"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:1"), QStringLiteral("Root/Bracket:1/Bodies"),
               QStringLiteral("Root/Bracket:1/Plate:1"), QStringLiteral("Root/Bracket:1/Plate:1/Bodies")},
              __LINE__);

    // The root as Target, Collapse target: its own row stays open, every
    // row under it folds.
    at.allOpen();
    CHECK(panel.foldForActivation(Action::CollapseTarget, c1, QStringLiteral("O1"), c0, QString()).isEmpty());
    at.expect({QStringLiteral("Root")}, __LINE__);
    // The root as Previous (it holds every target), Collapse previous,
    // expand target: its other branches fold, the path to Cover:1 stays
    // open, Cover:1 opens.
    at.allOpen();
    panel.foldForActivation(Action::CollapsePreviousExpandTarget, c0, QString(), c3, QStringLiteral("O3"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Parts"), QStringLiteral("Root/Parts/Cover:1"),
               QStringLiteral("Root/Parts/Cover:1/Bodies")},
              __LINE__);
    // Back to the root, Collapse previous, expand target: everything opens
    // but Cover:1, which folds.
    at.allFolded();
    panel.foldForActivation(Action::CollapsePreviousExpandTarget, c3, QStringLiteral("O3"), c0, QString());
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bodies"), QStringLiteral("Root/Bracket:1"),
               QStringLiteral("Root/Bracket:1/Bodies"), QStringLiteral("Root/Bracket:1/Plate:1"),
               QStringLiteral("Root/Bracket:1/Plate:1/Bodies"), QStringLiteral("Root/Bracket:2"),
               QStringLiteral("Root/Bracket:2/Bodies"), QStringLiteral("Root/Bracket:2/Plate:1"),
               QStringLiteral("Root/Bracket:2/Plate:1/Bodies"), QStringLiteral("Root/Parts")},
              __LINE__);

    // A component placed twice, no occurrence known (Undo, Redo): its first
    // row in sight, the Plate of the open Bracket:2...
    at.allFolded();
    at.setOpen(QStringLiteral("Root/Bracket:2"), true);
    CHECK(panel.foldForActivation(Action::ExpandTarget, c0, QString(), c2, QString()) == QStringLiteral("O2/O12"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Bracket:2/Plate:1"),
               QStringLiteral("Root/Bracket:2/Plate:1/Bodies")},
              __LINE__);
    // ... else, none in sight, its first row (Bracket:1's), opened to.
    at.allFolded();
    CHECK(panel.foldForActivation(Action::ExpandTarget, c0, QString(), c2, QString()) == QStringLiteral("O1/O11"));
    at.expect({QStringLiteral("Root"), QStringLiteral("Root/Bracket:1"), QStringLiteral("Root/Bracket:1/Plate:1"),
               QStringLiteral("Root/Bracket:1/Plate:1/Bodies")},
              __LINE__);
    // Previous's occurrence gone (a stale one): its first row in sight.
    at.allOpen();
    at.setOpen(QStringLiteral("Root/Bracket:1"), false);
    panel.foldForActivation(Action::CollapsePreviousCollapseTarget, c2, QStringLiteral("O9/O19"), c3,
                            QStringLiteral("O3"));
    CHECK(!at.open(QStringLiteral("Root/Bracket:2/Plate:1")));
    CHECK(at.open(QStringLiteral("Root/Bracket:2")));
    CHECK(at.open(QStringLiteral("Root/Bracket:1/Plate:1"))); // under the folded Bracket:1, kept

    // A selection set's link: the component's own row in its occurrence.
    at.allFolded();
    QString linkOccurrence;
    QString linkUid;
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      if (row.node.isSetMember() && row.node.type == BrowserNode::Type::Component) {
        linkOccurrence = row.node.occurrence;
        linkUid = row.node.uid;
      }
    }
    CHECK(linkUid == c2);
    CHECK(linkOccurrence == QStringLiteral("O2/O12"));
    CHECK(panel.foldForActivation(Action::ExpandTarget, c0, QString(), linkUid, linkOccurrence) ==
          QStringLiteral("O2/O12"));
    CHECK(at.open(QStringLiteral("Root/Bracket:2/Plate:1")));
    CHECK(at.open(QStringLiteral("Root/Bracket:2/Plate:1/Bodies")));
    CHECK(!at.open(QStringLiteral("Root/Bracket:1")));

    // A component without a row: nothing changes.
    at.allOpen();
    {
      const QHash<QString, bool> before = at.states();
      CHECK(panel.foldForActivation(Action::CollapsePreviousCollapseTarget, c1, QStringLiteral("O1"),
                                    QStringLiteral("C9"), QString())
                .isEmpty());
      CHECK(at.states() == before);
    }
  }
  setChromeStyle(was);
}

} // namespace

int browserActivationActionTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("browser_activation_action"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();
  followTests();
  panelTests(ChromeStyle::Docked, false, "Docked");
  panelTests(ChromeStyle::Floating, false, "Floating Card");
  panelTests(ChromeStyle::Floating, true, "Floating Rows");

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(browserActivationActionTests);
