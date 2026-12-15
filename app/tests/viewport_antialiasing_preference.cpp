// SPDX-License-Identifier: MIT
// Preferences › Display › Anti-aliasing (mitcad#5002, GitHub
// mitcad/Mitcad#1649; view/ViewportAntialiasingPreference.hpp):
// - nothing saved: Auto, today's choice;
// - each choice saved and read back as the next start reads it, by its id,
//   every window told once per change with the choice, nothing told when
//   nothing changes;
// - Preferences' preview tells the windows without saving;
// - an unknown id kept in the settings read as Auto;
// - kept on this computer: an exported settings file does not carry it.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/SettingsTransfer.hpp"
#include "view/ViewportAntialiasingPreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "viewport_antialiasing_preference.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/viewportAntialiasing");

} // namespace

int viewportAntialiasingPreferenceTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadViewportAntialiasingTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadViewportAntialiasingTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);
  int told = 0;
  ViewportAntialiasing last = ViewportAntialiasing::Auto;
  const QMetaObject::Connection counting =
      QObject::connect(&ViewportAntialiasingNotifier::instance(), &ViewportAntialiasingNotifier::changed,
                       [&told, &last](ViewportAntialiasing choice) {
                         ++told;
                         last = choice;
                       });

  // Nothing saved: Auto, and saving it changes nothing drawn.
  CHECK(savedViewportAntialiasing() == ViewportAntialiasing::Auto);
  CHECK(!saveViewportAntialiasing(ViewportAntialiasing::Auto));
  CHECK(told == 0);

  // Each other choice: saved by its id, read back, the windows told once.
  int expected = 0;
  for (const ViewportAntialiasing choice : {ViewportAntialiasing::Off, ViewportAntialiasing::Samples2,
                                            ViewportAntialiasing::Samples4, ViewportAntialiasing::Samples8}) {
    CHECK(saveViewportAntialiasing(choice));
    ++expected;
    CHECK(QSettings().value(kKey).toString() == viewportAntialiasingId(choice));
    CHECK(savedViewportAntialiasing() == choice);
    CHECK(told == expected);
    CHECK(last == choice);
    CHECK(!saveViewportAntialiasing(choice)); // no change
    CHECK(told == expected);
  }

  // The preview: told, not saved.
  previewViewportAntialiasing(ViewportAntialiasing::Off);
  CHECK(told == expected + 1);
  CHECK(last == ViewportAntialiasing::Off);
  CHECK(savedViewportAntialiasing() == ViewportAntialiasing::Samples8);

  // An unknown id kept: Auto.
  QSettings().setValue(kKey, QStringLiteral("16x"));
  CHECK(savedViewportAntialiasing() == ViewportAntialiasing::Auto);

  // Restore Defaults: Auto saved again, the windows told.
  QSettings().setValue(kKey, QStringLiteral("4x"));
  told = 0;
  CHECK(saveViewportAntialiasing(ViewportAntialiasing::Auto));
  CHECK(savedViewportAntialiasing() == ViewportAntialiasing::Auto);
  CHECK(told == 1);
  CHECK(last == ViewportAntialiasing::Auto);

  // Kept on this computer: no group of the settings transfer carries it.
  CHECK(settingsGroupOf(kKey).isEmpty());

  QObject::disconnect(counting);
  if (before.isValid()) {
    QSettings().setValue(kKey, before);
  } else {
    QSettings().remove(kKey);
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}

MITCAD_UNIT_TEST(viewportAntialiasingPreferenceTests);
