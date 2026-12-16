// SPDX-License-Identifier: MIT
// The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): a press
// on a row's eye that moves past the drag distance sets every further row
// whose eye the pointer passes to the first row's new state. What it does
// with each row, the name of its undo step, the rows it has passed, its log
// line and the scrolling at the rows' edges; plain Qt Core, read by the
// unit test eye_swipe. The Browser's side: BrowserTree (BrowserPanel.cpp),
// the commands: BrowserController::eyeSwipePassed (BrowserEyeSwipe.cpp).
#pragma once

#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::eye_swipe {

// A row with an eye the swipe passes, as its eye shows it now.
struct Row {
  bool shown = false;            // its eye on
  bool isolatedOut = false;      // dimmed by Isolate (kEyeIsolatedRole)
  bool hiddenWithParent = false; // hidden by an occurrence above (kEyeParentRole)
  bool followsCondition = false; // a body or an occurrence that follows Show When
};

// What the swipe does with a row: set it to the swipe's state, or leave
// it: already in that state, dimmed by Isolate, hidden by an occurrence
// above it, left to its Show When condition (as the bulk Hide/Show does).
enum class Pass { Set, Already, Isolated, HiddenWithParent, Condition };

// The row's pass when the swipe shows (`show`) or hides.
Pass pass(const Row& row, bool show);

// What a row changed is, for the undo step's name: Hide Bodies, Show
// Components, Hide Selection (as Hide/Show names its step).
enum class Kind { Body, Occurrence, Other };
enum class Label { Bodies, Components, Selection };
Label label(const QVector<Kind>& kinds);

// The rows passed, each once: moving back over a row keeps it as set.
class Passed {
public:
  // A new swipe from the row `first` (passed already: its press set it).
  void start(const QString& first);
  // Of `keys` (the rows the pointer passed, in order), those not passed
  // before, now passed.
  QStringList take(const QStringList& keys);
  bool contains(const QString& key) const { return m_keys.contains(key); }

private:
  QSet<QString> m_keys;
};

// The swipe's end for the log: "Eye swipe Root/Bodies/Pin 1: hidden 3
// (Pin 2, Pin 3, Pin 4)", with "; left 1 (Pin 5)" for the rows it left as
// they were for Isolate, an occurrence above or Show When.
QString endLine(const QString& first, bool show, const QStringList& set, const QStringList& left);
// Esc during the swipe: "Eye swipe Root/Bodies/Pin 1: taken back 4".
QString takenBackLine(const QString& first, int rows);

// The rows scrolled by a swipe at their edges (Wanted 7): -1 with the
// pointer at `y` within `band` pixels of the viewport's top or above it,
// 1 within `band` of its bottom (`height`) or below it, 0 between.
int scrollDirection(int y, int height, int band);

} // namespace mitcad::eye_swipe
