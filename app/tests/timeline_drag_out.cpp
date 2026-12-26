// SPDX-License-Identifier: MIT
// Drag the Timeline out by its edge (mitcad#6989, Preferences › Browser and
// Timeline): on without a saved choice; off saved (the next start reads it)
// and read back; the windows told once per change and not for the same
// choice again; Restore Defaults' on written over no choice without telling
// them; kept when Restore Default Layout forgets the Timeline window's
// group; carried by settings export and import with the other preferences,
// which leave the window's place on this computer. The drag itself is
// checked by the UI test timeline-drag-out.
#include "UnitTests.hpp"
#include "browser/BrowserPreferences.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_drag_out.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("floating/timelineDragOut");

// What the settings file holds now, as the next start reads it.
QString savedValue() {
  QSettings settings;
  settings.sync();
  return settings.value(kKey).toString();
}

void preferenceTests() {
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::timelineDragOutChanged,
                       [&told] { ++told; });

  // The default: on, nothing saved.
  CHECK(!QSettings().contains(kKey));
  CHECK(timelineDragOut());

  // Off saved and read back; the windows told once.
  setTimelineDragOut(false);
  CHECK(savedValue() == QStringLiteral("false"));
  CHECK(!timelineDragOut());
  CHECK(told == 1);
  setTimelineDragOut(false); // no change
  CHECK(told == 1);

  // Restore Default Layout forgets the Timeline window's group
  // (MainWindow::forgetTimelinePanelSettings), not the preference.
  QSettings().setValue(QStringLiteral("floating/timelineWindow/detached"), true);
  QSettings().remove(QStringLiteral("floating/timelineWindow"));
  CHECK(!QSettings().contains(QStringLiteral("floating/timelineWindow/detached")));
  CHECK(!timelineDragOut());

  // Restore Defaults saves on.
  setTimelineDragOut(true);
  CHECK(savedValue() == QStringLiteral("true"));
  CHECK(timelineDragOut());
  CHECK(told == 2);

  // On saved over no choice (Restore Defaults on fresh settings): written,
  // the windows not told.
  QSettings().remove(kKey);
  setTimelineDragOut(true);
  CHECK(savedValue() == QStringLiteral("true"));
  CHECK(told == 2);
  QSettings().remove(kKey);

  // Settings export and import carry it with the other preferences, and
  // leave the window's place.
  CHECK(settingsGroupOf(kKey) == QStringLiteral("preferences"));
  CHECK(settingsGroupOf(QStringLiteral("floating/timelineWindow/geometry")).isEmpty());
  QObject::disconnect(counting);
}

} // namespace

int timelineDragOutTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("timeline_drag_out"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(timelineDragOutTests);
