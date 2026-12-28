// SPDX-License-Identifier: MIT
// A joint drag's previews (mitcad#7018): asked one at a time, the moves
// merged, and asked again when the job that held the model ends, also when
// the pointer rests. And the answers a session keeps for the document as it
// is: a job that only reads (a drag's preview) drops none.
#include "UnitTests.hpp"
#include "DragPreviewTurn.hpp"
#include "framework/KeptAnswers.hpp"

#include <cstdio>
#include <functional>
#include <vector>

namespace {

int failures = 0;

void check(bool ok, const char* text, int line) {
  if (!ok) {
    std::printf("drag_preview_turn.cpp:%d: check failed: %s\n", line, text);
    ++failures;
  }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

// The window's side: a model another job may hold, its idle calls, and
// where the last preview asked for the component.
struct Drag {
  mitcad::DragPreviewTurn turn;
  bool held = false;
  int pointer = 0;
  int shown = 0;
  int asked = 0;
  int running = -1; // where the preview that runs was asked for
  std::vector<std::function<void()>> idleCalls;

  void move(int to) {
    pointer = to;
    turn.moved();
    query();
  }
  void query() {
    if (!turn.asks()) {
      return;
    }
    const bool started = !held;
    if (started) {
      ++asked;
      running = pointer;
    }
    if (turn.waitsForModel(started)) {
      idleCalls.push_back([this] {
        turn.idle();
        query();
      });
    }
  }
  void answer() {
    shown = running;
    turn.answered();
    query();
  }
  void release() {
    held = false;
    std::vector<std::function<void()>> calls;
    calls.swap(idleCalls);
    for (const std::function<void()>& call : calls) {
      call();
    }
  }
};

void previewsAreMerged() {
  Drag drag;
  drag.move(1);
  drag.move(2);
  drag.move(3);
  CHECK(drag.asked == 1);
  drag.answer();
  CHECK(drag.shown == 1);
  CHECK(drag.asked == 2);
  drag.answer();
  CHECK(drag.shown == 3);
  CHECK(!drag.turn.querying());
  CHECK(drag.idleCalls.empty());
}

void aRestingPointerIsReached() {
  Drag drag;
  drag.held = true;
  drag.move(1);
  drag.move(2);
  // Asked for once however many moves were refused.
  CHECK(drag.asked == 0);
  CHECK(drag.idleCalls.size() == 1);
  // The other job ends and the pointer does not move any more.
  drag.release();
  CHECK(drag.asked == 1);
  drag.answer();
  CHECK(drag.shown == 2);
  // Held again right at the idle point: waited for again.
  drag.held = true;
  drag.move(5);
  std::vector<std::function<void()>> calls;
  calls.swap(drag.idleCalls);
  CHECK(calls.size() == 1);
  calls.front()();
  CHECK(drag.idleCalls.size() == 1);
  drag.release();
  drag.answer();
  CHECK(drag.shown == 5);
}

void readsKeepTheAnswers() {
  mitcad::KeptAnswers kept;
  const int one = 0;
  const int other = 0;
  const QByteArray request("{\"query\":\"profiles\"}");
  const mitcad::QueryAnswer answer{QJsonValue(7), QByteArray("7")};
  kept.keep(&one, request, answer);
  const quint64 changes = kept.changes();
  kept.jobStarts(mitcad::JobEffect::ReadsOnly);
  CHECK(kept.changes() == changes);
  const auto found = kept.find(&one, request);
  CHECK(found && found->text == answer.text);
  // Another document's answers are not this one's.
  CHECK(!kept.find(&other, request));
  kept.jobStarts(mitcad::JobEffect::MayChange);
  CHECK(kept.changes() == changes + 1);
  CHECK(!kept.find(&one, request));
}

} // namespace

int dragPreviewTurnTests() {
  failures = 0;
  previewsAreMerged();
  aRestingPointerIsReached();
  readsKeepTheAnswers();
  return failures;
}

MITCAD_UNIT_TEST(dragPreviewTurnTests);
