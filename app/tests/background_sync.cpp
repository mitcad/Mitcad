// SPDX-License-Identifier: MIT
// Git projects follow their remote by themselves (mitcad#2348): what an
// answer of `background_sync` says in the log ("Background sync: Shop took
// 2 versions", "… left: local changes: …") and in a project's marks (why it
// was left as it is, the failure's class), and when a listed project is
// synced again.
#include "UnitTests.hpp"
#include "files/BackgroundSyncText.hpp"

#include <cstdio>

#include <QDateTime>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "background_sync.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject failure(const char* cls, const char* message) {
  return {{QStringLiteral("outcome"), QStringLiteral("left")},
          {QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QLatin1String(cls)},
                       {QStringLiteral("message"), QLatin1String(message)},
                       {QStringLiteral("detail"), QString()}}}};
}

void loggedTests() {
  const QJsonObject took{{QStringLiteral("outcome"), QStringLiteral("took")},
                         {QStringLiteral("taken"), 2},
                         {QStringLiteral("error"), QJsonValue()}};
  CHECK(background::logged(took) == QStringLiteral("took 2 versions"));
  CHECK(background::changed(took));
  CHECK(background::words(took).isEmpty() && background::problem(took).isEmpty());
  const QJsonObject sent{{QStringLiteral("outcome"), QStringLiteral("sent")}, {QStringLiteral("sent"), 1}};
  CHECK(background::logged(sent) == QStringLiteral("sent 1 version"));
  CHECK(background::changed(sent));
  const QJsonObject same{{QStringLiteral("outcome"), QStringLiteral("up_to_date")}};
  CHECK(background::logged(same) == QStringLiteral("up to date"));
  CHECK(!background::changed(same) && background::words(same).isEmpty());
  // Left as it is: the reason in the log, the words in the marks.
  const QJsonObject local{{QStringLiteral("outcome"), QStringLiteral("left")},
                          {QStringLiteral("left"), QStringLiteral("local_changes")},
                          {QStringLiteral("reason"), QStringLiteral("local changes: notes.txt has changes no version holds")}};
  CHECK(background::logged(local).startsWith(QStringLiteral("left: local changes")));
  CHECK(!background::changed(local));
  CHECK(background::words(local).contains(QStringLiteral("local changes not recorded")));
  CHECK(background::problem(local).isEmpty());
  QJsonObject conflict = local;
  conflict.insert(QStringLiteral("left"), QStringLiteral("conflict"));
  CHECK(background::words(conflict).contains(QStringLiteral("Sync asks what to keep")));
  QJsonObject diverged = local;
  diverged.insert(QStringLiteral("left"), QStringLiteral("diverged"));
  CHECK(background::words(diverged).contains(QStringLiteral("Sync combines them")));
  QJsonObject off = local;
  off.insert(QStringLiteral("left"), QStringLiteral("off"));
  CHECK(background::words(off).startsWith(QStringLiteral("Get newer versions automatically is off")));
  // A refused sign-in: nothing changed, the marks' problem and words.
  const QJsonObject refused = failure("auth_failed", "The server refused the sign-in.");
  CHECK(background::logged(refused) == QStringLiteral("left: sign-in refused: The server refused the sign-in."));
  CHECK(background::problem(refused) == QStringLiteral("auth_failed"));
  CHECK(background::words(refused).contains(QStringLiteral("refused the sign-in")));
  CHECK(!background::changed(refused));
  const QJsonObject offline = failure("network", "No connection.");
  CHECK(background::logged(offline).startsWith(QStringLiteral("left: offline")));
  CHECK(background::problem(offline) == QStringLiteral("network"));
  // A cancel (MitCad closing) leaves no problem to show.
  const QJsonObject cancelled = failure("cancelled", "cancelled");
  CHECK(background::problem(cancelled).isEmpty() && background::words(cancelled).isEmpty());
}

void dueTests() {
  const QDateTime now = QDateTime::fromSecsSinceEpoch(1795435200); // 2026-11-23 12:00 UTC
  // Not synced yet: at once.
  CHECK(background::due(QDateTime(), 10, now));
  // Every 10 minutes.
  CHECK(!background::due(now.addSecs(-9 * 60), 10, now));
  CHECK(background::due(now.addSecs(-10 * 60), 10, now));
  // Never on its own (0), only at the Start page's show.
  CHECK(!background::due(now.addSecs(-24 * 3600), 0, now));
  // Tests: seconds instead.
  CHECK(background::due(now.addSecs(-5), 10, now, 5));
  CHECK(!background::due(now.addSecs(-4), 10, now, 5));
}

} // namespace

int backgroundSyncTests() {
  failures = 0;
  loggedTests();
  dueTests();
  return failures;
}
MITCAD_UNIT_TEST(backgroundSyncTests);
