// SPDX-License-Identifier: MIT
// The Browser's and the timeline's folds kept for a design's next opening
// (mitcad#6572, GitHub mitcad/Mitcad#1918): the setting written and read
// again as after a restart, each design its own, none for an unsaved
// design, everything as it opens by itself forgotten, the oldest designs
// beyond the kept number dropped, a damaged setting read as none; and a
// BrowserPanel that opens a design as it was left: rows folded and opened
// by the user, a row that is gone passed over and not kept again, a new row
// at its default, the fold that fits a long design no choice of the user's;
// and the width the panel's rows ask for while its card stays collapsed after
// a restart (mitcad#7577): the same as once the panel shows; and a row the
// user folded that no selection shown, no owner's mark opens (mitcad#8049).
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DesignFolds.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Selection.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QByteArray>
#include <QCoreApplication>
#include <QHash>
#include <QLatin1String>
#include <QSettings>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_folds.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kBracket = QStringLiteral("/work/designs/Bracket.mitcad");
const QString kPlate = QStringLiteral("/work/designs/Plate.mitcad");

DesignFolds someFolds() {
  DesignFolds folds;
  folds.rows.insert(QStringLiteral("component@O1"), false);
  folds.rows.insert(QStringLiteral("origin"), true);
  folds.groups.insert(DesignFolds::groupKey(QStringLiteral("Posts"), QStringLiteral("F4")), true);
  folds.groups.insert(DesignFolds::groupKey(QStringLiteral("Frame"), QStringLiteral("F7")), false);
  // The timeline's operations of mounts and the mounts left open
  // (mitcad#7328).
  folds.openMountSets.insert(QStringLiteral("C5"));
  folds.openMounts.insert(QStringLiteral("C6"));
  folds.openMounts.insert(QStringLiteral("C7"));
  return folds;
}

void switchTests() {
  // On unless MITCAD_REMEMBER_DESIGN_FOLDS is 0 (the UI test libraries').
  const char* const name = "MITCAD_REMEMBER_DESIGN_FOLDS";
  const QByteArray before = qgetenv(name);
  const bool had = qEnvironmentVariableIsSet(name);
  qunsetenv(name);
  CHECK(designFoldsRemembered());
  qputenv(name, "1");
  CHECK(designFoldsRemembered());
  qputenv(name, "0");
  CHECK(!designFoldsRemembered());
  if (had) {
    qputenv(name, before);
  } else {
    qunsetenv(name);
  }
}

void settingTests() {
  // A group's name may have the separator in it.
  const QString key = DesignFolds::groupKey(QStringLiteral("Left|Right"), QStringLiteral("F4"));
  CHECK(DesignFolds::groupName(key) == QStringLiteral("Left|Right"));

  const QTemporaryDir folder;
  CHECK(folder.isValid());
  const QString file = folder.filePath(QStringLiteral("folds.ini"));
  {
    QSettings settings(file, QSettings::IniFormat);
    CHECK(DesignFolds::load(settings, kBracket).isEmpty());
    someFolds().save(settings, kBracket);
    DesignFolds other;
    other.rows.insert(QStringLiteral("bodies@"), false);
    other.save(settings, kPlate);
    // A design without a file has none.
    someFolds().save(settings, QString());
    CHECK(DesignFolds::load(settings, QString()).isEmpty());
  }
  {
    // Read again, as after a restart: each design its own.
    QSettings settings(file, QSettings::IniFormat);
    CHECK(DesignFolds::load(settings, kBracket) == someFolds());
    const DesignFolds plate = DesignFolds::load(settings, kPlate);
    CHECK(plate.rows.size() == 1);
    CHECK(!plate.rows.value(QStringLiteral("bodies@"), true));
    CHECK(plate.groups.isEmpty());
    CHECK(plate.openMountSets.isEmpty() && plate.openMounts.isEmpty());
    DesignFolds mounts; // nothing folded but a set left open: kept
    mounts.openMountSets.insert(QStringLiteral("C5"));
    CHECK(!mounts.isEmpty());
    CHECK(DesignFolds::fromText(mounts.toText()) == mounts);
    // Nothing to keep: forgotten, the other design's kept.
    DesignFolds().save(settings, kPlate);
    CHECK(DesignFolds::load(settings, kPlate).isEmpty());
    CHECK(DesignFolds::load(settings, kBracket) == someFolds());
    DesignFolds().save(settings, kBracket);
    CHECK(settings.allKeys().isEmpty());
  }
  {
    // One design more than are kept: the one kept longest ago goes.
    QSettings settings(file, QSettings::IniFormat);
    const auto path = [](int index) { return QStringLiteral("/work/designs/Part%1.mitcad").arg(index); };
    const int kept = DesignFolds::kKeptDesigns;
    for (int index = 0; index < kept; ++index) {
      someFolds().save(settings, path(index));
    }
    someFolds().save(settings, path(0)); // closed again: the newest now
    someFolds().save(settings, path(kept));
    CHECK(DesignFolds::load(settings, path(0)) == someFolds());
    CHECK(DesignFolds::load(settings, path(1)).isEmpty());
    CHECK(DesignFolds::load(settings, path(2)) == someFolds());
    CHECK(DesignFolds::load(settings, path(kept)) == someFolds());
    CHECK(settings.allKeys().size() == kept + 1); // and their order
  }
  CHECK(DesignFolds::fromText(QStringLiteral("not json")).isEmpty());
  CHECK(DesignFolds::fromText(QStringLiteral("[1, 2]")).isEmpty());
  const DesignFolds damaged = DesignFolds::fromText(QStringLiteral("{\"open\": [3, \"origin\"], \"folded\": 4}"));
  CHECK(damaged.rows.size() == 1);
  CHECK(damaged.rows.value(QStringLiteral("origin"), false));

  // The cards' state goes with the layout's settings; a design's folds
  // stay on this computer.
  CHECK(settingsGroupOf(QLatin1String(kBrowserCardCollapsedKey)) == QStringLiteral("layout"));
  CHECK(settingsGroupOf(QLatin1String(kTimelineListCardCollapsedKey)) == QStringLiteral("layout"));
  CHECK(settingsGroupOf(QStringLiteral("designFolds/order")).isEmpty());
}

// Root (C0) with a body and, for each name, a component of that name with a
// body, placed once: O<first> the first, O<first + 1> the second, …
DocumentSnapshot design(const QStringList& names, int first = 1) {
  DocumentSnapshot snapshot;
  const auto add = [&snapshot](const QString& uid, const QString& name, const QString& bodyUid) {
    DocumentSnapshot::Body body;
    body.uid = bodyUid;
    body.name = name + QStringLiteral(" body");
    body.component = uid;
    body.visible = true;
    snapshot.bodies.insert(body.uid, body);
    DocumentSnapshot::Component component;
    component.uid = uid;
    component.name = name;
    component.bodies = QStringList{bodyUid};
    snapshot.components.append(component);
  };
  add(QStringLiteral("C0"), QStringLiteral("Root"), QStringLiteral("F100.b0"));
  for (int index = 0; index < names.size(); ++index) {
    const int number = first + index;
    add(QStringLiteral("C%1").arg(number), names.at(index), QStringLiteral("F%1.b0").arg(number));
    DocumentSnapshot::Occurrence placed;
    placed.uid = QStringLiteral("O%1").arg(number);
    placed.path = placed.uid;
    placed.name = names.at(index) + QStringLiteral(":1");
    placed.component = QStringLiteral("C%1").arg(number);
    placed.visible = true;
    snapshot.occurrences.append(placed);
  }
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

QTreeWidgetItem* rowAt(const BrowserPanel& panel, const QString& path) {
  auto* tree = panel.findChild<QTreeWidget*>();
  if (tree == nullptr) {
    return nullptr;
  }
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    QString at = (*it)->text(0);
    for (const QTreeWidgetItem* parent = (*it)->parent(); parent != nullptr; parent = parent->parent()) {
      at = parent->text(0) + QLatin1Char('/') + at;
    }
    if (at == path) {
      return *it;
    }
  }
  return nullptr;
}

// A row's state: 1 open, 0 folded, -1 no such row.
int state(const BrowserPanel& panel, const QString& path) {
  const QTreeWidgetItem* row = rowAt(panel, path);
  return row == nullptr ? -1 : (row->isExpanded() ? 1 : 0);
}

void setOpen(const BrowserPanel& panel, const QString& path, bool open) {
  if (QTreeWidgetItem* row = rowAt(panel, path)) {
    row->setExpanded(open);
  }
  QCoreApplication::processEvents();
}

// `panel` opens a design with the folds kept for it, with `room` pixels for
// the rows, until the opening's fit is over.
void open(BrowserPanel& panel, const DocumentSnapshot& snapshot, const QHash<QString, bool>& folds, int room) {
  panel.setAvailableHeight([room] { return room; });
  panel.resize(360, 900);
  panel.show();
  panel.designOpened(folds);
  panel.rebuild(snapshot, false);
  for (int turn = 0; turn < 5; ++turn) {
    QCoreApplication::processEvents();
  }
}

constexpr int kRoomy = 5000;
constexpr int kLow = 40;

void panelTests() {
  const QString frame = QStringLiteral("Root/Frame:1");
  const QString lid = QStringLiteral("Root/Lid:1");
  const QString bodies = QStringLiteral("Root/Bodies");
  const QString origin = QStringLiteral("Root/Origin");
  const DocumentSnapshot whole = design({QStringLiteral("Frame"), QStringLiteral("Lid")});

  // Opened and closed with nothing folded or opened: nothing to keep.
  QHash<QString, bool> left;
  {
    BrowserPanel panel;
    open(panel, whole, {}, kRoomy);
    CHECK(state(panel, frame) == 1);
    CHECK(state(panel, origin) == 0);
    CHECK(panel.rowFolds().isEmpty());
    // A component folded, the Origin folder opened.
    setOpen(panel, frame, false);
    setOpen(panel, origin, true);
    left = panel.rowFolds();
    CHECK(left.size() == 2);
  }
  // Opened again (another panel, as after a restart), with too little room
  // for the rows: as left, not folded to fit; a refresh keeps it, and the
  // same is kept once more.
  {
    BrowserPanel panel;
    open(panel, whole, left, kLow);
    CHECK(state(panel, frame) == 0);
    CHECK(state(panel, origin) == 1);
    CHECK(state(panel, lid) == 1);
    CHECK(state(panel, bodies) == 1);
    panel.rebuild(whole, false);
    CHECK(state(panel, frame) == 0);
    CHECK(panel.rowFolds() == left);
    // Another design in the same panel: none of these.
    open(panel, design({QStringLiteral("Frame")}), {}, kRoomy);
    CHECK(state(panel, frame) == 1);
    CHECK(state(panel, origin) == 0);
    CHECK(panel.rowFolds().isEmpty());
  }
  // Changed elsewhere: Frame deleted, Knob new. Knob at its default, the
  // state of Frame's row kept no more.
  {
    BrowserPanel panel;
    open(panel, design({QStringLiteral("Lid"), QStringLiteral("Knob")}, 2), left, kRoomy);
    CHECK(state(panel, frame) == -1);
    CHECK(state(panel, QStringLiteral("Root/Knob:1")) == 1);
    CHECK(state(panel, origin) == 1);
    CHECK(panel.rowFolds().size() == 1);
  }
  // A design folded because its rows would not fit: no choice of the
  // user's, until a row is opened.
  {
    BrowserPanel panel;
    open(panel, whole, {}, kLow);
    CHECK(state(panel, frame) == 0);
    CHECK(state(panel, bodies) == 0);
    CHECK(panel.rowFolds().isEmpty());
    setOpen(panel, bodies, true);
    const QHash<QString, bool> chosen = panel.rowFolds();
    CHECK(!chosen.isEmpty());
    BrowserPanel again;
    open(again, whole, chosen, kLow);
    CHECK(state(again, QStringLiteral("Root")) == 1);
    CHECK(state(again, bodies) == 1);
    CHECK(state(again, frame) == 0);
  }
}

// The Rows background's width (mitcad#7577, GitHub mitcad/Mitcad#2049): by
// the rows and the height they get, whatever size a panel that never showed
// happens to have.
void rowsWidthTests() {
  const ChromeStyle before = chromeStyle();
  setChromeStyle(ChromeStyle::Floating); // the only layout with that background
  const QString name = QStringLiteral("Bracket-for-the-left-side-motor-unit");
  const DocumentSnapshot whole = design({name, QStringLiteral("Lid")});
  const auto rowsOnBoxes = [](BrowserPanel& panel) {
    panel.setRowsBackground(true);
    panel.setScrollBarOnLeft(true);
  };
  {
    BrowserPanel shown;
    rowsOnBoxes(shown);
    open(shown, whole, {}, kRoomy);
    const int high = shown.contentHeight();
    const int wide = shown.rowsWidth(high);
    shown.resize(wide, high);
    QCoreApplication::processEvents();
    CHECK(!shown.rowPlaces(QStringLiteral("Root/") + name + QStringLiteral(":1")).name.isEmpty());
    CHECK(!shown.rowPlaces(QStringLiteral("Root/") + name + QStringLiteral(":1")).elided);
    BrowserPanel hidden;
    rowsOnBoxes(hidden);
    hidden.rebuild(whole, false);
    // Small and large, as a hidden panel may be; the last height leaves only
    // the first rows in sight and a scroll bar beside them.
    for (const QSize& size : {QSize(100, 30), QSize(640, 480)}) {
      hidden.resize(size);
      CHECK(hidden.rowsWidth(high) == wide);
      CHECK(hidden.rowsWidth(kLow) == shown.rowsWidth(kLow));
    }
    CHECK(shown.rowsWidth(kLow) < wide);
  }
  {
    // Rows that do not fit are folded once the panel shows: the width is
    // that of the folded rows before it too.
    constexpr int kFewRows = 100;
    BrowserPanel shown;
    rowsOnBoxes(shown);
    open(shown, whole, {}, kFewRows);
    CHECK(state(shown, QStringLiteral("Root/Bodies")) == 0);
    BrowserPanel hidden;
    rowsOnBoxes(hidden);
    hidden.setAvailableHeight([] { return kFewRows; });
    hidden.designOpened({});
    hidden.rebuild(whole, false);
    CHECK(hidden.rowsWidth(kFewRows) == shown.rowsWidth(kFewRows));
  }
  setChromeStyle(before);
}

// A selection shown (a refresh, a pick) and the marks of a pick's owner never
// open a row the user folded (mitcad#8049): the tree scrolls to that row.
void userFoldTests() {
  const QString frame = QStringLiteral("Root/Frame:1");
  const QString frameBody = frame + QStringLiteral("/Bodies/Frame body");
  const QString rootBodies = QStringLiteral("Root/Bodies");
  const QStringList names{QStringLiteral("Frame"), QStringLiteral("Lid"), QStringLiteral("Knob"),
                          QStringLiteral("Post"), QStringLiteral("Rail")};
  const DocumentSnapshot whole = design(names);
  const auto body = [](int number) {
    return SelectionItem{SelectKind::Body, QStringLiteral("F%1.b0").arg(number), QString(), QString(),
                         QStringLiteral("O%1").arg(number)};
  };
  const auto selected = [](const BrowserPanel& panel, const QString& path) {
    const QTreeWidgetItem* row = rowAt(panel, path);
    return row != nullptr && row->isSelected();
  };
  // `row`, folded by MitCad, is above the body `item` and not above `other`:
  // Cycle Bodies opens it and folds it again, and a pick still opens it.
  // Folded by the user before the cycle, it stays the user's.
  const auto cycleKeepsFold = [](BrowserPanel& panel, const SelectionItem& item, const SelectionItem& other,
                                 const QString& row) {
    const int before = failures;
    const auto cycled = [&] {
      const QVector<BrowserPanel::OpenedRow> opened = panel.openAbove(item);
      CHECK(state(panel, row) == 1);
      panel.foldRowKeys(opened);
      CHECK(state(panel, row) == 0);
    };
    CHECK(state(panel, row) == 0);
    cycled();
    panel.showSelection({item});
    CHECK(state(panel, row) == 1);
    panel.showSelection({other});
    setOpen(panel, row, false);
    cycled();
    panel.showSelection({item});
    CHECK(state(panel, row) == 0);
    if (failures != before) {
      std::fprintf(stderr, "design_folds.cpp: the row cycled was %s\n", qPrintable(row));
    }
  };
  QHash<QString, bool> left;
  {
    BrowserPanel panel;
    open(panel, whole, {}, kRoomy);
    // Folded with its body selected: a refresh of that selection, then
    // another pick and back.
    panel.showSelection({body(1)});
    setOpen(panel, frame, false);
    panel.rebuild(whole, false);
    panel.showSelection({body(1)});
    CHECK(state(panel, frame) == 0);
    CHECK(selected(panel, frameBody));
    // Too low for the rows, scrolled away from Frame's: the pick brings
    // Frame's row into sight, still folded.
    panel.resize(360, 120);
    QCoreApplication::processEvents();
    auto* tree = panel.findChild<QTreeWidget*>();
    panel.showSelection({body(5)});
    tree->scrollToBottom();
    CHECK(!tree->viewport()->rect().contains(tree->visualItemRect(rowAt(panel, frame)).center()));
    panel.showSelection({body(1)});
    CHECK(state(panel, frame) == 0);
    CHECK(selected(panel, frameBody));
    CHECK(tree->viewport()->rect().contains(tree->visualItemRect(rowAt(panel, frame)).center()));
    // The owner of a picked face.
    panel.showSelection({});
    tree->scrollToBottom();
    panel.setOwnerMarks({body(1)});
    CHECK(state(panel, frame) == 0);
    CHECK(tree->viewport()->rect().contains(tree->visualItemRect(rowAt(panel, frame)).center()));
    // Find in Browser opens it.
    CHECK(panel.revealItem(body(1)));
    CHECK(state(panel, frame) == 1);
    // Collapse All is the user's too.
    panel.collapseAll();
    panel.showSelection({body(2)});
    CHECK(state(panel, QStringLiteral("Root/Lid:1")) == 0);
    setOpen(panel, QStringLiteral("Root/Lid:1"), true);
    left = panel.rowFolds();
  }
  // Opened again as it was left.
  {
    BrowserPanel panel;
    open(panel, whole, left, kRoomy);
    panel.showSelection({body(1)});
    CHECK(state(panel, frame) == 0);
    CHECK(state(panel, rootBodies) == 0);
  }
  // Folded by the opening because the rows would not fit: a pick opens it.
  {
    BrowserPanel panel;
    open(panel, whole, {}, kLow);
    CHECK(state(panel, frame) == 0);
    panel.resize(360, 120);
    QCoreApplication::processEvents();
    panel.showSelection({body(1)});
    CHECK(state(panel, frame) == 1);
    cycleKeepsFold(panel, body(2), body(1), QStringLiteral("Root/Lid:1"));
  }
  // The other folds of MitCad's own: an inserted component's rows, and a
  // folder closed by default, here one of the Bodies folder.
  {
    DocumentSnapshot inserted = design(names + QStringList{QStringLiteral("Clip")});
    inserted.bodies[QStringLiteral("F1.b0")].folder = QStringLiteral("Glass");
    BrowserPanel panel;
    open(panel, whole, {}, kRoomy);
    panel.foldInserted(QStringLiteral("O6"));
    panel.rebuild(inserted, false);
    cycleKeepsFold(panel, body(6), body(2), QStringLiteral("Root/Clip:1"));
    cycleKeepsFold(panel, body(1), body(2), frame + QStringLiteral("/Bodies/Glass"));
  }
}

} // namespace

int designFoldsTests() {
  failures = 0;
  switchTests();
  settingTests();
  panelTests();
  rowsWidthTests();
  userFoldTests();
  return failures;
}
MITCAD_UNIT_TEST(designFoldsTests);
