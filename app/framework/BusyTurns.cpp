// SPDX-License-Identifier: MIT
#include "BusyTurns.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QScopeGuard>
#include <QThread>
#include <QtLogging>

namespace mitcad {

namespace {

struct Waiting {
  QPointer<QObject> context;
  QString key;
  std::function<void()> call;
};

struct State {
  int depth = 0;
  QString label;
  int everyMs = BusyTurns::kEveryMs;
  QElapsedTimer sinceTurn; // since the scope began or the loop last turned
  int turns = 0;
  qint64 longest = 0;
  bool turning = false;
  std::vector<Waiting> waiting;
  int lastTurns = 0;
  qint64 lastLongest = 0;
};

State& state() {
  static State held;
  return held;
}

bool onUiThread() {
  const QCoreApplication* application = QCoreApplication::instance();
  return application != nullptr && QThread::currentThread() == application->thread();
}

void queue(const QPointer<QObject>& context, std::function<void()> call) {
  if (context.isNull() || !call) {
    return;
  }
  QMetaObject::invokeMethod(context.data(), std::move(call), Qt::QueuedConnection);
}

} // namespace

int BusyTurns::everyFromEnvironment() {
  bool ok = false;
  const int set = qEnvironmentVariableIntValue("MITCAD_BUSY_TURN_MS", &ok);
  return ok && set >= 0 ? set : kEveryMs;
}

BusyTurns::Scope::Scope(const QString& label, int everyMs) {
  if (!onUiThread()) {
    return;
  }
  State& held = state();
  if (held.depth++ > 0) {
    return; // joins the outer step: its label, its time and its turns
  }
  held.label = label;
  held.everyMs = everyMs >= 0 ? everyMs : everyFromEnvironment();
  held.turns = 0;
  held.longest = 0;
  held.sinceTurn.start();
}

BusyTurns::Scope::~Scope() {
  if (!onUiThread()) {
    return;
  }
  State& held = state();
  if (held.depth == 0 || --held.depth > 0) {
    return;
  }
  held.longest = std::max(held.longest, held.sinceTurn.elapsed());
  held.sinceTurn.invalidate();
  held.lastTurns = held.turns;
  held.lastLongest = held.longest;
  if (held.turns > 0 || held.longest >= held.everyMs) {
    qInfo().noquote() << QStringLiteral("Event loop during %1: turned %2 times, at most %3 ms between turns")
                             .arg(held.label)
                             .arg(held.turns)
                             .arg(held.longest);
  }
  std::vector<Waiting> waiting = std::move(held.waiting);
  held.waiting.clear();
  for (Waiting& call : waiting) {
    queue(call.context, std::move(call.call));
  }
}

void BusyTurns::turnIfDue() {
  State& held = state();
  if (held.depth == 0 || held.turning || !held.sinceTurn.isValid() || !onUiThread()) {
    return;
  }
  const qint64 ran = held.sinceTurn.elapsed();
  if (ran < held.everyMs) {
    return;
  }
  held.longest = std::max(held.longest, ran);
  held.turning = true;
  const auto done = qScopeGuard([&held] {
    held.turning = false;
    ++held.turns;
    held.sinceTurn.restart();
  });
  // As a job's wait before its progress dialog (MainWindow::waitForJob):
  // the input waits for the step's end, in its order; the sockets too (a
  // second instance's file, the MCP server), which could start another
  // step.
  QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents | QEventLoop::ExcludeSocketNotifiers);
}

bool BusyTurns::turning() { return state().turning; }

bool BusyTurns::active() { return state().depth > 0; }

void BusyTurns::afterScope(QObject* context, const QString& key, std::function<void()> call) {
  if (context == nullptr || !call) {
    return;
  }
  State& held = state();
  if (held.depth == 0 || !onUiThread()) {
    queue(QPointer<QObject>(context), std::move(call));
    return;
  }
  for (Waiting& waiting : held.waiting) {
    if (waiting.context == context && waiting.key == key) {
      waiting.call = std::move(call);
      return;
    }
  }
  held.waiting.push_back({QPointer<QObject>(context), key, std::move(call)});
}

int BusyTurns::lastTurns() { return state().lastTurns; }

qint64 BusyTurns::lastLongestMs() { return state().lastLongest; }

} // namespace mitcad
