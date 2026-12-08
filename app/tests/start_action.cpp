// SPDX-License-Identifier: MIT
// Start action (mitcad#3546): the preference's stored ids and Preferences'
// texts; the step a launch takes for each choice: with no recent design,
// with only imported files, with an openable last design (the newest native
// one), with a missing one, and with a launch's own request (a link, a file
// the system opens) or recovery first; and the setting documents/startAction
// read back after a restart (an unknown value and an older installation's
// kept start/showAtLaunch "off" read as the Start page), saved by the
// defaults, in the Preferences group of the settings transfer.
#include "UnitTests.hpp"
#include "files/StartAction.hpp"
#include "framework/AppSettings.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>
#include <optional>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QSettings>
#include <QStringList>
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

void idTests() {
  CHECK((startActions() == QList<StartAction>{StartAction::StartPage, StartAction::NewDesign,
                                              StartAction::OpenLastDesign, StartAction::BrowseForFile}));
  QStringList ids;
  for (const StartAction action : startActions()) {
    ids << startActionId(action);
    CHECK(startActionFromId(startActionId(action)) == std::optional<StartAction>(action));
    CHECK(!startActionToolTip(action).isEmpty());
  }
  // The same ids the settings take, the default first.
  CHECK(ids == GeneralSettings::startActionIds());
  CHECK(ids.first() == QStringLiteral("start_page"));
  CHECK(!startActionFromId(QStringLiteral("welcome")).has_value());
  CHECK(!startActionFromId(QString()).has_value());
  // Sentence case, the Start page by its name.
  CHECK(startActionLabel(StartAction::StartPage) == QStringLiteral("Show Start page"));
  CHECK(startActionLabel(StartAction::NewDesign) == QStringLiteral("New design"));
  CHECK(startActionLabel(StartAction::OpenLastDesign) == QStringLiteral("Open last design"));
  CHECK(startActionLabel(StartAction::BrowseForFile) == QStringLiteral("Browse for a file"));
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

void settingTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("start_action"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());

  // A fresh profile: the Start page.
  CHECK(GeneralSettings::load().startAction == QStringLiteral("start_page"));
  CHECK(savedStartAction() == StartAction::StartPage);
  // An upgraded one that kept the retired Show start page at launch off:
  // the Start page still.
  QSettings().setValue(QStringLiteral("start/showAtLaunch"), false);
  CHECK(savedStartAction() == StartAction::StartPage);

  // Each choice read back as saved (after a restart: a new load).
  for (const StartAction action : startActions()) {
    GeneralSettings general = GeneralSettings::load();
    general.startAction = startActionId(action);
    general.save();
    CHECK(QSettings().value(QStringLiteral("documents/startAction")).toString() == startActionId(action));
    CHECK(GeneralSettings::load().startAction == startActionId(action));
    CHECK(savedStartAction() == action);
  }
  // Another setting saved keeps it.
  {
    GeneralSettings general = GeneralSettings::load();
    general.quitOnLastClose = !general.quitOnLastClose;
    general.save();
    CHECK(savedStartAction() == StartAction::BrowseForFile);
  }
  // An unknown value (an edited settings file, the reporter's wording) is
  // the Start page.
  QSettings().setValue(QStringLiteral("documents/startAction"), QStringLiteral("Show Welcome screen"));
  CHECK(GeneralSettings::load().startAction == QStringLiteral("start_page"));
  CHECK(savedStartAction() == StartAction::StartPage);
  // The defaults (Restore Defaults saves them): the Start page.
  QSettings().setValue(QStringLiteral("documents/startAction"), QStringLiteral("new_design"));
  CHECK(savedStartAction() == StartAction::NewDesign);
  GeneralSettings{}.save();
  CHECK(savedStartAction() == StartAction::StartPage);

  // Exported and imported with the other preferences.
  CHECK(settingsGroupOf(QStringLiteral("documents/startAction")) == QStringLiteral("preferences"));

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
}

} // namespace

int startActionTests() {
  failures = 0;
  idTests();
  stepTests();
  settingTests();
  return failures;
}

MITCAD_UNIT_TEST(startActionTests);
