// SPDX-License-Identifier: MIT
// The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): which
// rows a swipe takes (the first row's type under the same parent row,
// mitcad#6255, GitHub mitcad/Mitcad#1855), what it does with each (rows of
// mixed states end in the first row's new state; rows dimmed by Isolate,
// hidden by an occurrence above or following Show When are left), its undo
// step's name, each row passed once, its log lines and the scrolling at the
// rows' edges; its calls in the order they came while the model is busy, one
// undo step (mitcad#5186). Through the real UI:
// tools/ui-browser-eye-swipe-group-test.sh and, scrolling the rows,
// tools/ui-browser-long-list-test.sh.
#include "UnitTests.hpp"
#include "browser/EyeSwipe.hpp"

#include <cstdio>
#include <utility>
#include <vector>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "eye_swipe.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::eye_swipe;

Row row(bool shown) {
  Row made;
  made.shown = shown;
  return made;
}

} // namespace

int eyeSwipeTests() {
  // Only rows of the first row's type under the same parent row
  // (mitcad#6255); the numbers stand for Browser row types.
  constexpr int kOrigin = 1;
  constexpr int kBodies = 2;
  constexpr int kBody = 3;
  constexpr int kSketch = 4;
  constexpr int kComponent = 5;
  const QString root = QStringLiteral("component@");
  const Group body{kBody, QStringLiteral("bodies@")};
  const Group bodyBeside{kBody, QStringLiteral("bodies@")};
  const Group bodyElsewhere{kBody, QStringLiteral("bodies@O1")}; // another component's Bodies
  const Group sketch{kSketch, QStringLiteral("sketches@")};
  CHECK(sameGroup(body, bodyBeside));
  CHECK(!sameGroup(body, bodyElsewhere));
  CHECK(!sameGroup(body, sketch));
  // Rows of one parent, each a type of its own: Origin alone.
  const Group origin{kOrigin, root};
  const Group bodies{kBodies, root};
  const Group component{kComponent, root};
  CHECK(!sameGroup(origin, bodies));
  CHECK(!sameGroup(origin, component));
  CHECK(!sameGroup(bodies, component));
  // Components beside each other, not one inside another; rows at the top.
  const Group componentInside{kComponent, QStringLiteral("component@O1")};
  CHECK(sameGroup(component, component));
  CHECK(!sameGroup(component, componentInside));
  const Group top{kComponent, QString()};
  CHECK(sameGroup(top, top));
  CHECK(!sameGroup(top, component));

  // Mixed states: a swipe that hides sets the shown rows, leaves the
  // hidden ones; one that shows the other way round.
  CHECK(pass(row(true), false) == Pass::Set);
  CHECK(pass(row(false), false) == Pass::Already);
  CHECK(pass(row(false), true) == Pass::Set);
  CHECK(pass(row(true), true) == Pass::Already);
  // Dimmed by Isolate or hidden by an occurrence above: left, whichever way.
  Row isolated = row(false);
  isolated.isolatedOut = true;
  CHECK(pass(isolated, true) == Pass::Isolated);
  CHECK(pass(isolated, false) == Pass::Isolated);
  Row underHidden = row(false);
  underHidden.hiddenWithParent = true;
  CHECK(pass(underHidden, true) == Pass::HiddenWithParent);
  CHECK(pass(underHidden, false) == Pass::HiddenWithParent);
  // Show When: left to its condition when it would change, else already so.
  Row conditioned = row(true);
  conditioned.followsCondition = true;
  CHECK(pass(conditioned, false) == Pass::Condition);
  CHECK(pass(conditioned, true) == Pass::Already);

  // The undo step's name, as Hide/Show's.
  CHECK(label({Kind::Body, Kind::Body}) == Label::Bodies);
  CHECK(label({Kind::Occurrence, Kind::Occurrence}) == Label::Components);
  CHECK(label({Kind::Body, Kind::Occurrence}) == Label::Selection);
  CHECK(label({Kind::Other}) == Label::Selection);
  CHECK(label({}) == Label::Selection);

  // Each row once; moving back keeps it as set; the first row is passed.
  Passed passed;
  passed.start(QStringLiteral("body:F2.b0@"));
  CHECK(passed.contains(QStringLiteral("body:F2.b0@")));
  CHECK(passed.take({QStringLiteral("body:F2.b0@"), QStringLiteral("body:F3.b0@")}) ==
        QStringList{QStringLiteral("body:F3.b0@")});
  CHECK(passed.take({QStringLiteral("body:F4.b0@"), QStringLiteral("body:F3.b0@"), QString()}) ==
        QStringList{QStringLiteral("body:F4.b0@")});
  CHECK(passed.take({QStringLiteral("body:F3.b0@"), QStringLiteral("body:F2.b0@")}).isEmpty());
  passed.start(QStringLiteral("body:F3.b0@"));
  CHECK(!passed.contains(QStringLiteral("body:F2.b0@")));

  // The log lines.
  CHECK(endLine(QStringLiteral("Root/Bodies/Pin 1"), false,
                {QStringLiteral("Pin 2"), QStringLiteral("Pin 3"), QStringLiteral("Pin 4")}, {}) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: hidden 3 (Pin 2, Pin 3, Pin 4)"));
  CHECK(endLine(QStringLiteral("Root/Bodies/Pin 1"), true, {}, {QStringLiteral("Pin 5")}) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: shown 0; left 1 (Pin 5)"));
  CHECK(otherGroupLine(QStringLiteral("Root/Sketches/Sketch1")) ==
        QStringLiteral("Eye swipe row Root/Sketches/Sketch1: other group"));
  CHECK(takenBackLine(QStringLiteral("Root/Bodies/Pin 1"), 4) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: taken back 4"));

  // Scrolling at the edges of a 300 px viewport with a 20 px band.
  CHECK(scrollDirection(-15, 300, 20) == -1);
  CHECK(scrollDirection(5, 300, 20) == -1);
  CHECK(scrollDirection(150, 300, 20) == 0);
  CHECK(scrollDirection(290, 300, 20) == 1);
  CHECK(scrollDirection(340, 300, 20) == 1);
  // A short viewport keeps its middle still.
  CHECK(scrollDirection(15, 45, 20) == 0);
  CHECK(scrollDirection(10, 0, 20) == 0);

  // The eye's calls in order (mitcad#5186). The model's undo steps as the
  // controller makes them: the press remembers the depth and makes a step,
  // the start takes the press's depth, each row a step, the end merges the
  // steps after the start's depth into one.
  struct Steps {
    int depth = 0;
    int pressMark = -1;
    int swipeMark = -1;
    QStringList order;
    void press() {
      order << QStringLiteral("press");
      pressMark = depth;
      ++depth;
    }
    void start() {
      order << QStringLiteral("start");
      swipeMark = pressMark >= 0 ? pressMark : depth;
    }
    void row() {
      order << QStringLiteral("row");
      ++depth;
    }
    void end() {
      order << QStringLiteral("end");
      if (depth > swipeMark + 1) {
        depth = swipeMark + 1;
      }
    }
  };
  {
    // The model busy at the press; idle again before the swipe's start
    // comes, the press still waiting for the host's idle call: the start
    // waits behind it, and the swipe is one undo step.
    Steps steps;
    bool busy = true;
    std::vector<InOrder::Call> idle;
    InOrder calls([&busy] { return busy; }, [&idle](InOrder::Call call) { idle.push_back(std::move(call)); });
    calls.call([&steps] { steps.press(); });
    CHECK(calls.waiting() == 1);
    CHECK(idle.size() == 1u);
    CHECK(steps.order.isEmpty());
    busy = false;
    calls.call([&steps] { steps.start(); });
    calls.call([&steps] { steps.row(); });
    calls.call([&steps] { steps.row(); });
    calls.call([&steps] { steps.end(); });
    for (const InOrder::Call& call : idle) {
      call(); // the host's idle call, late: nothing left to run
    }
    CHECK(calls.waiting() == 0);
    CHECK(steps.order == (QStringList{QStringLiteral("press"), QStringLiteral("start"), QStringLiteral("row"),
                                      QStringLiteral("row"), QStringLiteral("end")}));
    CHECK(steps.swipeMark == 0);
    CHECK(steps.depth == 1); // one undo step
  }
  {
    // Busy through the whole swipe: everything runs at the idle call, in
    // order; one undo step.
    Steps steps;
    bool busy = true;
    std::vector<InOrder::Call> idle;
    InOrder calls([&busy] { return busy; }, [&idle](InOrder::Call call) { idle.push_back(std::move(call)); });
    calls.call([&steps] { steps.press(); });
    calls.call([&steps] { steps.start(); });
    calls.call([&steps] { steps.row(); });
    calls.call([&steps] { steps.end(); });
    CHECK(calls.waiting() == 4);
    CHECK(idle.size() == 1u); // asked once
    busy = false;
    idle.front()();
    CHECK(calls.waiting() == 0);
    CHECK(steps.order.size() == 4 && steps.order.first() == QStringLiteral("press"));
    CHECK(steps.depth == 1);
  }
  {
    // The press's own command makes the model busy (a job, its event loop
    // delivers the swipe's start meanwhile): the start runs after the press
    // returns, not inside it.
    QStringList order;
    bool busy = false;
    std::vector<InOrder::Call> idle;
    InOrder calls([&busy] { return busy; }, [&idle](InOrder::Call call) { idle.push_back(std::move(call)); });
    calls.call([&] {
      order << QStringLiteral("press begins");
      busy = true;
      calls.call([&order] { order << QStringLiteral("start"); });
      busy = false;
      order << QStringLiteral("press ends");
    });
    CHECK(order == (QStringList{QStringLiteral("press begins"), QStringLiteral("press ends"), QStringLiteral("start")}));
    CHECK(idle.empty());
    CHECK(calls.waiting() == 0);
  }
  {
    // An idle model: each call at once, as before.
    int runs = 0;
    std::vector<InOrder::Call> idle;
    InOrder calls([] { return false; }, [&idle](InOrder::Call call) { idle.push_back(std::move(call)); });
    calls.call([&runs] { ++runs; });
    CHECK(runs == 1);
    CHECK(idle.empty());
  }
  return failures;
}
MITCAD_UNIT_TEST(eyeSwipeTests);
