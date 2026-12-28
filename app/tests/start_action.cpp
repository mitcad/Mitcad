// SPDX-License-Identifier: MIT
// Start action (mitcad#3546): the step a launch takes for each choice: with
// no recent design, with only imported files, with an openable last design
// (the newest native one), with a missing one, and with a launch's own
// request (a link, a file the system opens) or recovery first.
#include "UnitTests.hpp"
#include "files/StartAction.hpp"

#include <cstdio>

#include <QDir>
#include <QFile>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_action.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

bool touch(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write("{}") == 2;
}

void stepTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QDir dir(folder.path());
  const QString last = dir.filePath(QStringLiteral("last.mitcad"));
  const QString older = dir.filePath(QStringLiteral("older.MITCAD"));
  const QString imported = dir.filePath(QStringLiteral("part.step"));
  const QString gone = dir.filePath(QStringLiteral("gone.mitcad"));
  CHECK(touch(last));
  CHECK(touch(older));
  CHECK(touch(imported));

  // The last native design: imported files passed over, newest first.
  CHECK(lastNativeDesign({}).isEmpty());
  CHECK(lastNativeDesign({imported}).isEmpty());
  CHECK(lastNativeDesign({imported, last, older}) == last);
  CHECK(lastNativeDesign({older, last}) == older);

  // Show Start page: nothing more, whatever the list.
  StartActionStep step = planStartAction(StartAction::StartPage, QString(), {last});
  CHECK(step.run == StartAction::StartPage && step.why.isEmpty() && !step.lastMissing);

  // No history: the Start page, said in the log, nothing on the status line.
  step = planStartAction(StartAction::OpenLastDesign, QString(), {});
  CHECK(step.run == StartAction::StartPage);
  CHECK(step.why == QStringLiteral("no recent design"));
  CHECK(!step.lastMissing);
  step = planStartAction(StartAction::OpenLastDesign, QString(), {imported});
  CHECK(step.run == StartAction::StartPage && step.why == QStringLiteral("no recent design"));

  // An openable recent design: opened, the newest native one.
  step = planStartAction(StartAction::OpenLastDesign, QString(), {imported, last, older});
  CHECK(step.run == StartAction::OpenLastDesign);
  CHECK(step.path == last);
  CHECK(step.why.isEmpty());

  // The last design gone: the Start page, the status line says so; the
  // older one is not opened in its place.
  step = planStartAction(StartAction::OpenLastDesign, QString(), {gone, last});
  CHECK(step.run == StartAction::StartPage);
  CHECK(step.lastMissing);
  CHECK(step.path.isEmpty());
  CHECK(step.why == QStringLiteral("the last design is missing"));
  // A folder where the design was is no design either.
  const QString folderDesign = dir.filePath(QStringLiteral("folder.mitcad"));
  CHECK(dir.mkdir(QStringLiteral("folder.mitcad")));
  step = planStartAction(StartAction::OpenLastDesign, QString(), {folderDesign});
  CHECK(step.run == StartAction::StartPage && step.lastMissing);

  // New design and Browse for a file need no history.
  step = planStartAction(StartAction::NewDesign, QString(), {});
  CHECK(step.run == StartAction::NewDesign && step.path.isEmpty());
  step = planStartAction(StartAction::BrowseForFile, QString(), {});
  CHECK(step.run == StartAction::BrowseForFile && step.path.isEmpty());

  // A launch's own request, and recovery, come first: nothing runs.
  for (const QString& before : {QStringLiteral("a link opens"), QStringLiteral("the system opens a file"),
                                QStringLiteral("recovery came first")}) {
    for (const StartAction action : {StartAction::NewDesign, StartAction::OpenLastDesign,
                                     StartAction::BrowseForFile}) {
      step = planStartAction(action, before, {last});
      CHECK(step.run == StartAction::StartPage);
      CHECK(step.why == before);
      CHECK(!step.lastMissing);
      CHECK(step.path.isEmpty());
    }
  }
}

} // namespace

int startActionTests() {
  failures = 0;
  stepTests();
  return failures;
}

MITCAD_UNIT_TEST(startActionTests);
