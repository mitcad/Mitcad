// SPDX-License-Identifier: MIT
// The event loop's turns inside a long step on the UI thread (mitcad#5372,
// framework/BusyTurns.hpp): a turn only inside a scope and only when due,
// never inside a turn; the step's state while it turns; nested scopes join
// the outer one; the calls kept for the scope's end; the log line.
#include "UnitTests.hpp"
#include "framework/BusyTurns.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QMetaObject>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "busy_turns.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QStringList g_lines;
QtMessageHandler g_previous = nullptr;

void collect(QtMsgType type, const QMessageLogContext& context, const QString& message) {
  g_lines << message;
  if (g_previous != nullptr) {
    g_previous(type, context, message);
  }
}

int count(const QStringList& lines, const QString& prefix) {
  int found = 0;
  for (const QString& line : lines) {
    found += line.startsWith(prefix) ? 1 : 0;
  }
  return found;
}

} // namespace

int busyTurnsTests() {
  using mitcad::BusyTurns;
  failures = 0;
  g_lines.clear();
  g_previous = qInstallMessageHandler(collect);
  QCoreApplication::processEvents(); // nothing of an earlier test left queued
  QObject context;

  // No scope: no turn, nothing active.
  {
    bool ran = false;
    QMetaObject::invokeMethod(&context, [&ran] { ran = true; }, Qt::QueuedConnection);
    BusyTurns::turnIfDue();
    CHECK(!ran);
    CHECK(!BusyTurns::active());
    CHECK(!BusyTurns::turning());
    QCoreApplication::processEvents();
    CHECK(ran);
  }

  // A scope whose turn is not due yet: no turn, no line.
  {
    bool ran = false;
    {
      const BusyTurns::Scope step(QStringLiteral("slow step"), 60000);
      CHECK(BusyTurns::active());
      QMetaObject::invokeMethod(&context, [&ran] { ran = true; }, Qt::QueuedConnection);
      BusyTurns::turnIfDue();
      CHECK(!ran);
    }
    CHECK(!BusyTurns::active());
    CHECK(BusyTurns::lastTurns() == 0);
    CHECK(count(g_lines, QStringLiteral("Event loop during slow step:")) == 0);
    QCoreApplication::processEvents();
    CHECK(ran);
  }

  // Due at every point: the loop turns; inside the turn the step is
  // turning, and a point reached there turns nothing more.
  {
    int ran = 0;
    bool turningInside = false;
    bool activeInside = false;
    {
      const BusyTurns::Scope step(QStringLiteral("open test.mitcad"), 0);
      QMetaObject::invokeMethod(
          &context,
          [&] {
            ++ran;
            turningInside = BusyTurns::turning();
            activeInside = BusyTurns::active();
            BusyTurns::turnIfDue(); // no turn inside a turn
          },
          Qt::QueuedConnection);
      BusyTurns::turnIfDue();
      CHECK(ran == 1);
      CHECK(turningInside);
      CHECK(activeInside);
      CHECK(!BusyTurns::turning());
      // A nested scope joins the outer one: its turns are the outer's.
      {
        const BusyTurns::Scope part(QStringLiteral("a part"), 60000);
        QMetaObject::invokeMethod(&context, [&ran] { ++ran; }, Qt::QueuedConnection);
        BusyTurns::turnIfDue();
        CHECK(ran == 2);
      }
      CHECK(BusyTurns::active());
    }
    CHECK(!BusyTurns::active());
    CHECK(BusyTurns::lastTurns() == 2);
    CHECK(count(g_lines, QStringLiteral("Event loop during open test.mitcad: turned 2 times, at most ")) == 1);
    CHECK(count(g_lines, QStringLiteral("Event loop during a part:")) == 0);
  }

  // The calls kept for the scope's end: not on a turn, once after it; a
  // second call of the same context and key replaces the first.
  {
    QStringList calls;
    {
      const BusyTurns::Scope step(QStringLiteral("kept calls"), 0);
      BusyTurns::afterScope(&context, QStringLiteral("refresh"), [&calls] { calls << QStringLiteral("refresh 1"); });
      BusyTurns::afterScope(&context, QStringLiteral("refresh"), [&calls] { calls << QStringLiteral("refresh 2"); });
      BusyTurns::afterScope(&context, QStringLiteral("idle"), [&calls] { calls << QStringLiteral("idle"); });
      BusyTurns::turnIfDue();
      CHECK(calls.isEmpty());
    }
    CHECK(calls.isEmpty()); // queued, not called inside the scope's end
    QCoreApplication::processEvents();
    CHECK(calls == (QStringList{QStringLiteral("refresh 2"), QStringLiteral("idle")}));
    // No scope: queued at once.
    calls.clear();
    BusyTurns::afterScope(&context, QStringLiteral("refresh"), [&calls] { calls << QStringLiteral("now"); });
    CHECK(calls.isEmpty());
    QCoreApplication::processEvents();
    CHECK(calls == QStringList{QStringLiteral("now")});
  }

  // A call kept for a context that is gone is dropped.
  {
    bool ran = false;
    {
      const BusyTurns::Scope step(QStringLiteral("gone context"), 60000);
      QObject gone;
      BusyTurns::afterScope(&gone, QStringLiteral("refresh"), [&ran] { ran = true; });
    }
    QCoreApplication::processEvents();
    CHECK(!ran);
  }

  qInstallMessageHandler(g_previous);
  g_previous = nullptr;
  return failures;
}
MITCAD_UNIT_TEST(busyTurnsTests);
