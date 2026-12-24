// SPDX-License-Identifier: MIT
// Input while a sketch tool's own handler computes (mitcad#6161,
// sketch/ToolTurn.hpp). A stand-in of the tools that end with their last
// click's release (Symmetry started from the selection, Create Block,
// Paste): its press waits for a job in a real event loop, and is finished
// only after it. The release, or Esc, is sent inside that loop.
#include "UnitTests.hpp"

#include <cstdio>
#include <functional>
#include <stdexcept>

#include <QEventLoop>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QTimer>

#include "sketch/ToolTurn.hpp"

namespace {

using mitcad::sketch::ToolTurn;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_tool_turn.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

// The tool with the controller's part around it.
class Tool {
public:
  ToolTurn turn;
  QStringList done;
  bool running = true;
  bool finished = false;

  // The press: its job's wait runs an event loop, in which `during` comes.
  void press(const std::function<void()>& during) {
    turn.begin(true);
    QEventLoop loop;
    QTimer::singleShot(0, &loop, [&] {
      during();
      loop.quit(); // the job is done
    });
    loop.exec();
    finished = true;
    done << QStringLiteral("press");
    if (turn.end()) {
      turn.take(); // the model is idle at once here
    }
  }
  void release() {
    if (turn.keep(ToolTurn::Input::Release, [this] { release(); })) {
      return;
    }
    done << QStringLiteral("release");
    if (finished) {
      running = false;
    }
  }
  void escape() {
    if (turn.keep(ToolTurn::Input::Escape, [this] { escape(); })) {
      return;
    }
    done << QStringLiteral("escape");
    running = false;
  }
};

} // namespace

int sketchToolTurnTests() {
  failures = 0;

  // The reported order: the release inside the press's job ends the tool.
  {
    Tool tool;
    tool.press([&tool] {
      tool.release();
      CHECK(tool.done.isEmpty() && tool.turn.any());
    });
    CHECK(tool.done == QStringList({QStringLiteral("press"), QStringLiteral("release")}));
    CHECK(!tool.running && !tool.turn.any());
  }
  // Esc there too, and both in their order.
  {
    Tool tool;
    tool.press([&tool] { tool.escape(); });
    CHECK(tool.done == QStringList({QStringLiteral("press"), QStringLiteral("escape")}));
    CHECK(!tool.running);
    Tool both;
    both.press([&both] {
      both.release();
      both.escape();
    });
    CHECK(both.done == QStringList({QStringLiteral("press"), QStringLiteral("release"), QStringLiteral("escape")}));
  }
  // With no handler running nothing is held back.
  {
    Tool tool;
    tool.press([] {});
    CHECK(tool.running);
    tool.release();
    CHECK(tool.done.size() == 2 && !tool.running);
  }

  // Kept until the model is idle: what comes before that is behind it, and
  // a take() while another handler runs leaves it to that one's end.
  {
    ToolTurn turn;
    QStringList done;
    const auto give = [&](const QString& what) {
      if (!turn.keep(ToolTurn::Input::Press, [&done, what] { done << what; })) {
        done << what;
      }
    };
    turn.begin(true);
    give(QStringLiteral("a"));
    CHECK(turn.end());
    give(QStringLiteral("b"));
    CHECK(done.isEmpty());
    turn.begin(false);
    turn.take();
    CHECK(done.isEmpty());
    CHECK(turn.end());
    turn.take();
    CHECK(done == QStringList({QStringLiteral("a"), QStringLiteral("b")}));
    turn.take();
    CHECK(done.size() == 2);

    // Taken input that runs a handler of its own: what comes in that one's
    // job is after it, and after what waited already.
    done.clear();
    turn.begin(true);
    CHECK(turn.keep(ToolTurn::Input::Press, [&] {
      turn.begin(true);
      give(QStringLiteral("inside"));
      done << QStringLiteral("own");
      turn.end();
    }));
    give(QStringLiteral("next"));
    CHECK(turn.end());
    turn.take();
    CHECK(done == QStringList({QStringLiteral("own"), QStringLiteral("next"), QStringLiteral("inside")}));

    // An error on the way: the rest goes, later input is not held back.
    done.clear();
    turn.begin(false);
    CHECK(turn.keep(ToolTurn::Input::Press, [] { throw std::runtime_error("refused"); }));
    give(QStringLiteral("rest"));
    CHECK(turn.end());
    bool thrown = false;
    try {
      turn.take();
    } catch (const std::runtime_error&) {
      thrown = true;
    }
    CHECK(thrown && !turn.any());
    give(QStringLiteral("later"));
    CHECK(done == QStringList{QStringLiteral("later")});
  }

  // The release a dialog over the window took: only a press's, only behind
  // a dialog, only with the button up and none that came.
  {
    ToolTurn turn;
    turn.begin(true);
    CHECK(!turn.releaseLost(false)); // no dialog: it is still to come
    turn.begin(false);               // a value editor accepted by the press
    turn.blocked();
    CHECK(!turn.releaseLost(false)); // asked at the outermost end only
    turn.end();
    CHECK(turn.releaseLost(false));
    CHECK(!turn.releaseLost(true)); // still held: its own comes later
    CHECK(turn.keep(ToolTurn::Input::Release, [] {}));
    CHECK(!turn.releaseLost(false));
    turn.end();
    turn.take();
    turn.blocked(); // no handler runs: nothing is noted for the next press
    turn.begin(true);
    CHECK(!turn.releaseLost(false));
    turn.end();
    turn.begin(false); // a move
    turn.blocked();
    CHECK(!turn.releaseLost(false));
    turn.end();
  }

  return failures;
}
MITCAD_UNIT_TEST(sketchToolTurnTests);
