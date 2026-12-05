// SPDX-License-Identifier: MIT
// Preferences › Display › Brightness in Dark (mitcad#3285, GitHub
// mitcad/Mitcad#1114; view/ShadedBrightnessPreference.hpp):
// - nothing saved: 75 %, dimmer than the standard lighting;
// - the light theme always lit at 100 %, the dark theme at the saved level;
// - 40 % and 100 % saved and read back as the next start reads them,
//   every window told once per change with the level, nothing told when
//   nothing changes;
// - a value outside 40 to 100 bounded to it, whether chosen or kept in the
//   settings; a value that is no number read as the default;
// - the default saved again (Restore Defaults) tells the windows 75 %.
#include "UnitTests.hpp"

#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "view/ShadedBrightnessPreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shaded_brightness.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/darkShadedBrightness");

} // namespace

int shadedBrightnessTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.82.0-rc2 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadShadedBrightnessTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadShadedBrightnessTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  std::vector<int> told;
  const QMetaObject::Connection counting =
      QObject::connect(&ShadedBrightnessNotifier::instance(), &ShadedBrightnessNotifier::changed,
                       [&told](int percent) { told.push_back(percent); });

  // The range and the default: dimmer than the standard lighting.
  CHECK(kMinShadedBrightness == 40);
  CHECK(kMaxShadedBrightness == 100);
  CHECK(kDefaultDarkShadedBrightness == 75);
  CHECK(kStandardShadedBrightness == 100);
  CHECK(kDefaultDarkShadedBrightness < kStandardShadedBrightness);
  CHECK(boundedShadedBrightness(0) == 40);
  CHECK(boundedShadedBrightness(40) == 40);
  CHECK(boundedShadedBrightness(65) == 65);
  CHECK(boundedShadedBrightness(100) == 100);
  CHECK(boundedShadedBrightness(150) == 100);

  // The light theme always has the standard lighting; the dark theme the
  // level (bounded).
  CHECK(shadedBrightnessFor(false, 75) == 100);
  CHECK(shadedBrightnessFor(false, 40) == 100);
  CHECK(shadedBrightnessFor(true, 75) == 75);
  CHECK(shadedBrightnessFor(true, 100) == 100);
  CHECK(shadedBrightnessFor(true, 10) == 40);
  CHECK(shadedBrightnessFor(true, 120) == 100);

  // Nothing saved: 75 %, and saving it changes nothing lit.
  CHECK(savedDarkShadedBrightness() == 75);
  CHECK(shadedBrightnessFor(true, savedDarkShadedBrightness()) == 75);
  CHECK(!saveDarkShadedBrightness(75));
  CHECK(told.empty());

  // 100 %: the standard lighting in the dark theme too, saved, read back,
  // the windows told once with it.
  CHECK(saveDarkShadedBrightness(100));
  CHECK(QSettings().value(kKey).toInt() == 100);
  CHECK(savedDarkShadedBrightness() == 100);
  CHECK(told.size() == 1 && told.back() == 100);
  CHECK(!saveDarkShadedBrightness(100)); // no change
  CHECK(told.size() == 1);

  // 40 %: the other end.
  CHECK(saveDarkShadedBrightness(40));
  CHECK(savedDarkShadedBrightness() == 40);
  CHECK(told.size() == 2 && told.back() == 40);

  // Outside the range: bounded, so below 40 % is no change from 40 %.
  CHECK(!saveDarkShadedBrightness(5));
  CHECK(told.size() == 2);
  CHECK(saveDarkShadedBrightness(250));
  CHECK(QSettings().value(kKey).toInt() == 100);
  CHECK(told.size() == 3 && told.back() == 100);

  // Kept outside the range or as no number: read bounded, or as the default.
  QSettings().setValue(kKey, 300);
  CHECK(savedDarkShadedBrightness() == 100);
  QSettings().setValue(kKey, -3);
  CHECK(savedDarkShadedBrightness() == 40);
  QSettings().setValue(kKey, QStringLiteral("dim"));
  CHECK(savedDarkShadedBrightness() == 75);

  // Restore Defaults: 75 % saved again, the windows told.
  QSettings().setValue(kKey, 55);
  CHECK(savedDarkShadedBrightness() == 55);
  told.clear();
  CHECK(saveDarkShadedBrightness(kDefaultDarkShadedBrightness));
  CHECK(savedDarkShadedBrightness() == 75);
  CHECK(told.size() == 1 && told.back() == 75);

  QObject::disconnect(counting);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(shadedBrightnessTests);
