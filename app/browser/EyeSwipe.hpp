// SPDX-License-Identifier: MIT
// The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): a press
// on a row's eye that moves past the drag distance sets every further row
// of the first row's type under the same parent row (mitcad#6255) whose eye
// the pointer passes to the first row's new state. Which rows it takes, what
// it does with each, the name of its undo step, the rows it has passed, its
// log lines and the scrolling at the rows' edges; plain Qt Core, read by the
// unit test eye_swipe. The Browser's side: BrowserTree (BrowserPanel.cpp),
// the commands: BrowserController::eyeSwipePassed (BrowserEyeSwipe.cpp).
#pragma once

#include <deque>
#include <functional>

#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::eye_swipe {

// Which rows belong together (mitcad#6255, GitHub mitcad/Mitcad#1855): a
// row's type (BrowserNode::Type) and its parent row's key (empty at the top).
struct Group {
  int type = 0;
  QString parent;
};
// Whether a swipe that started on a row of `first` takes a row of `row`:
// only the same type under the same parent. A component's folders (Origin,
// Bodies, Sketches ...) are each a type of their own.
bool sameGroup(const Group& first, const Group& row);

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
// A row the pointer passed that is not of the first row's group: "Eye swipe
// row Root/Sketches/Sketch1: other group". It is neither set nor left.
QString otherGroupLine(const QString& row);
// Esc during the swipe: "Eye swipe Root/Bodies/Pin 1: taken back 4".
QString takenBackLine(const QString& first, int rows);

// The rows scrolled by a swipe at their edges (Wanted 7): -1 with the
// pointer at `y` within `band` pixels of the viewport's top or above it,
// 1 within `band` of its bottom (`height`) or below it, 0 between.
int scrollDirection(int y, int height, int band);

// The eye's calls in the order they came (mitcad#5186): the press, the
// swipe's start, the rows passed and its end. A call that comes while the
// model is busy (`busy`) waits until it is idle (`later`, the host's
// whenIdle), and every call after it waits behind it, also one that comes
// once the model is idle again before the waiting ones have run: the first
// row's press always runs (its undo depth remembered, its step made) before
// the swipe starts, so the swipe stays one undo step. A call made while
// another runs (a nested event loop) runs after it.
class InOrder {
public:
  using Call = std::function<void()>;
  InOrder(std::function<bool()> busy, std::function<void(Call)> later);
  // Runs `call` now when nothing waits and the model is idle, else after
  // the calls before it.
  void call(Call call);
  // The calls that wait.
  int waiting() const { return static_cast<int>(m_calls.size()); }

private:
  void run();

  std::function<bool()> m_busy;
  std::function<void(Call)> m_later;
  std::deque<Call> m_calls;
  bool m_running = false;   // a call runs (run() is on the stack)
  bool m_scheduled = false; // run() asked of `later`
};

} // namespace mitcad::eye_swipe
