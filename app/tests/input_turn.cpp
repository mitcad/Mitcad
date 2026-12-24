// SPDX-License-Identifier: MIT
// What reaches the model from an event handler while a job holds it
// (mitcad#6114, framework/InputTurn.hpp): a constraint tool's press in the
// wait of the job its hover had started, and a drawing's zero timer in the
// wait of Write Block's next step, read the document beside the worker. A
// stand-in of the window holds the model and keeps the calls for its idle
// point in order, as DocumentSession::whenIdle does.
#include "UnitTests.hpp"
#include "framework/InputTurn.hpp"
#include "framework/ModelBusy.hpp"

#include <cstdio>
#include <deque>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QEventLoop>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QWidget>

namespace {

class HeldModel {
public:
  bool held = false;

  bool modelHeld() const { return held; }
  void whenIdle(QObject*, std::function<void()> call) { m_calls.push_back(std::move(call)); }
  // The job ends: the calls run in their order, until one holds the model.
  void release() {
    held = false;
    while (!held && !m_calls.empty()) {
      const std::function<void()> next = std::move(m_calls.front());
      m_calls.pop_front();
      next();
    }
  }
  int waiting() const { return static_cast<int>(m_calls.size()); }

private:
  std::deque<std::function<void()>> m_calls;
};

} // namespace

int inputTurnTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "input turn: %s\n", message);
      ++failures;
    }
  };

  HeldModel model;
  QObject context;
  InputTurn turn;
  QStringList done;
  const auto give = [&](const QString& what) {
    if (!turn.waits(model, &context, [&done, what] { done << what; })) {
      done << what;
    }
  };

  // Nothing holds the model: the input goes on at once.
  give(QStringLiteral("a"));
  check(done == QStringList{QStringLiteral("a")} && !turn.any(), "an input waited for no job");

  // Held: the press and its release wait, and are taken once, in order.
  model.held = true;
  give(QStringLiteral("press"));
  give(QStringLiteral("release"));
  check(done.size() == 1 && turn.any(), "an input went on while the model was held");
  // The job has ended, its calls have not run yet: what comes now is behind.
  model.held = false;
  give(QStringLiteral("next"));
  check(done.size() == 1, "an input passed those that wait");
  model.release();
  check(done == QStringList({QStringLiteral("a"), QStringLiteral("press"), QStringLiteral("release"), QStringLiteral("next")}),
        "what waited was not taken once each, in its order");
  check(!turn.any(), "an input still waits after its turn");

  // An input that waited and starts a job: what it gives itself goes on, a
  // press in that job's wait waits for its end, behind nothing twice.
  done.clear();
  model.held = true;
  check(turn.waits(model, &context,
                   [&] {
                     give(QStringLiteral("own"));
                     model.held = true; // its job
                     give(QStringLiteral("nested"));
                   }),
        "the input did not wait");
  give(QStringLiteral("behind"));
  model.release();
  check(done == QStringList{QStringLiteral("own")}, "a press in the wait of an input's own job went on");
  model.release();
  check(done == QStringList({QStringLiteral("own"), QStringLiteral("behind"), QStringLiteral("nested")}),
        "the presses after an input's own job were not taken once");

  // Esc or another tool: what waits is dropped, what comes later is not.
  done.clear();
  model.held = true;
  give(QStringLiteral("dropped"));
  check(turn.drop() == 1 && !turn.any(), "the waiting input was not dropped");
  give(QStringLiteral("kept"));
  model.release();
  check(done == QStringList{QStringLiteral("kept")}, "a dropped input was taken, or the one after it was not");

  // A zero timer that fires while the model is held (the drafting
  // selection's refresh) waits for the idle point.
  done.clear();
  model.held = true;
  afterEventWhenReadable(model, &context, [&done] { done << QStringLiteral("refresh"); });
  for (int i = 0; i < 100 && model.waiting() == 0; ++i) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  check(done.isEmpty() && model.waiting() == 1, "a queued call read the held model");
  model.release();
  check(done == QStringList{QStringLiteral("refresh")}, "the queued call was not made once at the idle point");

  // A read that is refused rather than waits (a hover's snap).
  bool refused = false;
  model.held = true;
  try {
    refuseWhileHeld(model);
  } catch (const ModelBusy&) {
    refused = true;
  }
  check(refused, "a read of the held model was not refused");
  model.release();

  // A dialog's widget asks for its window's model; with none set nothing
  // holds it back.
  QWidget panel;
  const WindowModel before = std::exchange(windowModel(), WindowModel());
  check(!modelHeldFor(&panel), "a widget of no design window is held back");
  done.clear();
  windowModel().held = [&model](const QWidget*) { return model.held; };
  windowModel().whenIdle = [&model](QWidget* widget, std::function<void()> call) {
    model.whenIdle(widget, std::move(call));
  };
  model.held = true;
  onceReadable(&panel, [&done] { done << QStringLiteral("panel"); })();
  check(done.isEmpty(), "a panel's call read the held model");
  model.release();
  check(done == QStringList{QStringLiteral("panel")}, "a panel's call was not made once at the idle point");
  windowModel() = before;

  if (failures == 0) {
    std::printf("input turn tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(inputTurnTests);
