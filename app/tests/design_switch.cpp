// SPDX-License-Identifier: MIT
// Every open design within reach (mitcad#4515, GitHub mitcad/Mitcad#1557),
// the parts without windows (framework/DesignSwitch.hpp): the recently used
// order of the reporter's case (D01 … D20 opened, then D05, D17 and D09
// shown), where Next and Previous Design start and how their selection
// wraps, the Open Designs… search, the folders of designs of the same name,
// the keys matched to key events and the key whose release ends a switch,
// and Preferences › General › Ctrl+Tab switches for a new profile, one of
// an earlier version and a stored choice. The windows' side runs in the UI
// tests tools/ui-open-designs-list-test.sh and
// tools/ui-design-switch-keys-test.sh.
#include "UnitTests.hpp"
#include "framework/DesignSwitch.hpp"

#include <cstdio>

#include <QDir>
#include <QFileInfo>
#include <QKeySequence>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_switch.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString design(int number) { return QStringLiteral("D%1").arg(number, 2, 10, QLatin1Char('0')); }

void recentOrder() {
  // D01 … D20 opened in that order: each the most recent once opened.
  QStringList tabs;
  QStringList recent;
  for (int number = 1; number <= 20; ++number) {
    tabs << design(number);
    noteRecentlyShown(recent, design(number));
  }
  CHECK(recent.first() == design(20));
  CHECK(recent.last() == design(1));
  // Then D05, D17 and D09 shown.
  for (const int number : {5, 17, 9}) noteRecentlyShown(recent, design(number));
  QStringList expected{design(9), design(17), design(5)};
  for (int number = 20; number >= 1; --number) {
    if (number != 5 && number != 9 && number != 17) expected << design(number);
  }
  const QStringList order = completedRecentOrder(recent, tabs);
  CHECK(order == expected);
  CHECK(order.size() == 20);
  QStringList once = order;
  CHECK(once.removeDuplicates() == 0);
  // Next Design starts on the previous one (D17), Tab, Tab after it on D05.
  int selected = switchStartIndex(int(order.size()), false);
  CHECK(order.value(selected) == design(17));
  selected = wrappedIndex(selected, 1, int(order.size()));
  CHECK(order.value(selected) == design(5));
  // Previous Design starts on the least recent one (D01).
  CHECK(order.value(switchStartIndex(int(order.size()), true)) == design(1));
  // Shift+Tab right after Next Design: the current design, then the least
  // recent one.
  selected = switchStartIndex(int(order.size()), false);
  selected = wrappedIndex(selected, -1, int(order.size()));
  CHECK(order.value(selected) == design(9));
  selected = wrappedIndex(selected, -1, int(order.size()));
  CHECK(order.value(selected) == design(1));
  // A closed design leaves the order; one never shown here (moved in) is
  // completed after the others.
  QStringList closed = recent;
  closed.removeAll(design(17));
  QStringList open = tabs;
  open.removeAll(design(17));
  open << QStringLiteral("Moved");
  const QStringList completed = completedRecentOrder(closed, open);
  CHECK(!completed.contains(design(17)));
  CHECK(completed.last() == QStringLiteral("Moved"));
  // Two designs: the switch goes back and forth; one: nothing.
  CHECK(switchStartIndex(2, false) == 1);
  CHECK(switchStartIndex(2, true) == 1);
  CHECK(switchStartIndex(1, false) == -1);
  CHECK(wrappedIndex(0, 1, 0) == -1);
  CHECK(wrappedIndex(19, 1, 20) == 0);
  CHECK(wrappedIndex(0, -1, 20) == 19);
}

void search() {
  QStringList names;
  for (int number = 1; number <= 20; ++number) names << QStringLiteral("Overflow test design ") + design(number);
  CHECK(openDesignsMatches(names, QStringLiteral("d17")) == QList<int>{16});
  CHECK(openDesignsMatches(names, QStringLiteral("  D17 ")) == QList<int>{16});
  CHECK(openDesignsMatches(names, QStringLiteral("no such design")).isEmpty());
  CHECK(openDesignsMatches(names, QString()).size() == 20);
  // A part of the name: D10 … D19 (not D01, whose name has no "D1").
  CHECK(openDesignsMatches(names, QStringLiteral("D1")).size() == 10);
  CHECK(openDesignsMatches(names, QStringLiteral("D1")).first() == 9);
  CHECK(openDesignsMatches(names, QStringLiteral("d0")).size() == 9); // D01 … D09
}

void sameNames() {
  const QString first = QDir::cleanPath(QStringLiteral("/work/fixtures/Bracket.mitcad"));
  const QString second = QDir::cleanPath(QStringLiteral("/work/jigs/Bracket.mitcad"));
  const QStringList folders = sameNameFolders({QStringLiteral("Bracket"), QStringLiteral("Lid"), QStringLiteral("bracket"),
                                               QStringLiteral("Untitled")},
                                              {first, QStringLiteral("/work/Lid.mitcad"), second, QString()});
  CHECK(folders.size() == 4);
  // The folders as absolute paths (with a drive letter on Windows).
  CHECK(folders.at(0) == QDir::toNativeSeparators(QFileInfo(first).absolutePath()));
  CHECK(folders.at(0).endsWith(QStringLiteral("fixtures")));
  CHECK(folders.at(1).isEmpty());
  CHECK(folders.at(2) == QDir::toNativeSeparators(QFileInfo(second).absolutePath()));
  CHECK(folders.at(2).endsWith(QStringLiteral("jigs")));
  CHECK(folders.at(3).isEmpty());
}

void keys() {
  const QKeySequence next(Qt::CTRL | Qt::Key_Tab);
  const QKeySequence previous(Qt::CTRL | Qt::SHIFT | Qt::Key_Tab);
  CHECK(designSwitchKeyMatches(next, Qt::Key_Tab, Qt::ControlModifier));
  CHECK(!designSwitchKeyMatches(next, Qt::Key_Tab, Qt::ControlModifier | Qt::ShiftModifier));
  // Shift+Tab comes as Backtab with Shift.
  CHECK(designSwitchKeyMatches(previous, Qt::Key_Backtab, Qt::ControlModifier | Qt::ShiftModifier));
  CHECK(designSwitchKeyMatches(previous, Qt::Key_Tab, Qt::ControlModifier | Qt::ShiftModifier));
  CHECK(designSwitchKeyMatches(QKeySequence(Qt::CTRL | Qt::Key_PageDown), Qt::Key_PageDown,
                               Qt::ControlModifier | Qt::KeypadModifier));
  CHECK(designSwitchKeyMatches(QKeySequence(Qt::ALT | Qt::Key_Q), Qt::Key_Q, Qt::AltModifier));
  // A sequence of two keys is its action's, not matched here.
  CHECK(!designSwitchKeyMatches(QKeySequence(QStringLiteral("G, T")), Qt::Key_G, Qt::NoModifier));
  // Ctrl ends the switch, else Alt; Shift never; F8 switches at once.
  CHECK(designSwitchHoldKey(Qt::ControlModifier | Qt::ShiftModifier) == Qt::Key_Control);
  CHECK(designSwitchHoldKey(Qt::ControlModifier | Qt::AltModifier) == Qt::Key_Control);
  CHECK(designSwitchHoldKey(Qt::AltModifier) == Qt::Key_Alt);
  CHECK(designSwitchHoldKey(Qt::ShiftModifier) == Qt::Key_unknown);
  CHECK(designSwitchHoldKey(Qt::NoModifier) == Qt::Key_unknown);
}

void profiles() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  // A new profile: recently used order.
  {
    QSettings fresh(folder.filePath(QStringLiteral("new.ini")), QSettings::IniFormat);
    CHECK(settleDesignSwitchOrder(fresh) == QStringLiteral("new profile: recent"));
    CHECK(fresh.value(designSwitchOrderKey()).toString() == designSwitchOrderRecent());
    // Kept at the next start.
    CHECK(settleDesignSwitchOrder(fresh) == QStringLiteral("kept recent"));
  }
  // A profile of an earlier version (settings, but not this one): tab
  // order, kept through later starts and a user's choice kept too.
  {
    QSettings earlier(folder.filePath(QStringLiteral("earlier.ini")), QSettings::IniFormat);
    earlier.setValue(QStringLiteral("documents/openDesignsIn"), QStringLiteral("tabs"));
    CHECK(settleDesignSwitchOrder(earlier) == QStringLiteral("earlier profile: tabs"));
    CHECK(earlier.value(designSwitchOrderKey()).toString() == designSwitchOrderTabs());
    CHECK(settleDesignSwitchOrder(earlier) == QStringLiteral("kept tabs"));
    earlier.setValue(designSwitchOrderKey(), designSwitchOrderRecent());
    CHECK(settleDesignSwitchOrder(earlier) == QStringLiteral("kept recent"));
  }
}

int designSwitchTests() {
  recentOrder();
  search();
  sameNames();
  keys();
  profiles();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(designSwitchTests);
