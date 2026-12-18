// SPDX-License-Identifier: MIT
// Where a sketch's work steps show (mitcad#5214, GitHub mitcad/Mitcad#1705,
// Preferences › Display › Sketch steps): In place of the timeline without a
// saved choice; Above the timeline saved (the next start reads it) and read
// back; the windows told once per change and not for the same choice again;
// Restore Defaults' In place written over no choice without telling them;
// an unknown value read as In place; carried by settings export and import
// with the other preferences, and independent of the timeline's
// presentation.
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
    std::fprintf(stderr, "sketch_steps_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("timeline/sketchSteps");

// What the settings file holds now, as the next start reads it.
QString savedValue() {
  QSettings settings;
  settings.sync();
  return settings.value(kKey).toString();
}

void preferenceTests() {
  int told = 0;
  int presentationTold = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::sketchStepsPlaceChanged,
                       [&told] { ++told; });
  const QMetaObject::Connection presentationCounting = QObject::connect(
      &BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::timelinePresentationChanged,
      [&presentationTold] { ++presentationTold; });

  // The default: in place, nothing saved.
  CHECK(!QSettings().contains(kKey));
  CHECK(sketchStepsPlace() == SketchStepsPlace::InPlace);

  // The ids and back.
  CHECK(sketchStepsPlaceId(SketchStepsPlace::InPlace) == QStringLiteral("in-place"));
  CHECK(sketchStepsPlaceId(SketchStepsPlace::Above) == QStringLiteral("above"));
  CHECK(sketchStepsPlaceFromId(QStringLiteral("above")) == SketchStepsPlace::Above);
  CHECK(sketchStepsPlaceFromId(QStringLiteral("in-place")) == SketchStepsPlace::InPlace);
  CHECK(sketchStepsPlaceFromId(QString()) == SketchStepsPlace::InPlace);

  // Above saved and read back; the windows told once per change; the
  // timeline's presentation neither changed nor told.
  setSketchStepsPlace(SketchStepsPlace::Above);
  CHECK(savedValue() == QStringLiteral("above"));
  CHECK(sketchStepsPlace() == SketchStepsPlace::Above);
  CHECK(told == 1);
  setSketchStepsPlace(SketchStepsPlace::Above); // no change
  CHECK(told == 1);
  CHECK(timelinePresentation() == TimelinePresentation::Strip);
  CHECK(presentationTold == 0);

  // The History list leaves the choice as it is.
  setTimelinePresentation(TimelinePresentation::HistoryList);
  CHECK(sketchStepsPlace() == SketchStepsPlace::Above);
  CHECK(told == 1);
  setTimelinePresentation(TimelinePresentation::Strip);
  CHECK(presentationTold == 2);

  // Restore Defaults saves In place.
  setSketchStepsPlace(SketchStepsPlace::InPlace);
  CHECK(savedValue() == QStringLiteral("in-place"));
  CHECK(sketchStepsPlace() == SketchStepsPlace::InPlace);
  CHECK(told == 2);

  // In place saved over no choice (Restore Defaults on fresh settings):
  // written, the windows not told.
  QSettings().remove(kKey);
  setSketchStepsPlace(SketchStepsPlace::InPlace);
  CHECK(savedValue() == QStringLiteral("in-place"));
  CHECK(told == 2);

  // An unknown saved value is In place.
  QSettings().setValue(kKey, QStringLiteral("beside"));
  CHECK(sketchStepsPlace() == SketchStepsPlace::InPlace);
  QSettings().remove(kKey);

  // Settings export and import carry it with the other preferences.
  CHECK(settingsGroupOf(kKey) == QStringLiteral("preferences"));
  QObject::disconnect(counting);
  QObject::disconnect(presentationCounting);
  QSettings().remove(QStringLiteral("timeline/presentation"));
}

} // namespace

int sketchStepsPlaceTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("sketch_steps_place"));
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

MITCAD_UNIT_TEST(sketchStepsPlaceTests);
