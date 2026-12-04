// SPDX-License-Identifier: MIT
// Preferences › Display › Hidden edge style (mitcad#3313, GitHub
// mitcad/Mitcad#825; view/HiddenEdgeStylePreference.hpp):
// - nothing saved: Normal Dashes, the look the hidden edges always had;
// - each style saved and read back as the next start reads it, by its id,
//   every window told once per change, nothing told when nothing changes;
// - an unknown id kept in the settings read as Normal Dashes;
// - Normal Dashes saved again (Restore Defaults) tells the windows;
// - the settings transfer (export and import) carries the key with the
//   other preferences.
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
#include "view/HiddenEdgeStylePreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hidden_edge_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/hiddenEdgeStyle");

} // namespace

int hiddenEdgeStyleTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.81.0-rc1 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadHiddenEdgeStyleTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadHiddenEdgeStyleTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The setting as it was, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&HiddenEdgeStyleNotifier::instance(), &HiddenEdgeStyleNotifier::changed, [&told] { ++told; });

  // The ids, both ways.
  CHECK(hiddenEdgeStyleId(HiddenEdgeStyle::WideDashes) == QStringLiteral("wide"));
  CHECK(hiddenEdgeStyleId(HiddenEdgeStyle::NormalDashes) == QStringLiteral("normal"));
  CHECK(hiddenEdgeStyleId(HiddenEdgeStyle::CloseDashes) == QStringLiteral("close"));
  CHECK(hiddenEdgeStyleId(HiddenEdgeStyle::SolidLine) == QStringLiteral("solid"));
  for (const HiddenEdgeStyle style : {HiddenEdgeStyle::WideDashes, HiddenEdgeStyle::NormalDashes,
                                      HiddenEdgeStyle::CloseDashes, HiddenEdgeStyle::SolidLine}) {
    CHECK(hiddenEdgeStyleFromId(hiddenEdgeStyleId(style)) == style);
  }
  CHECK(!hiddenEdgeStyleFromId(QStringLiteral("dotted")).has_value());
  CHECK(!hiddenEdgeStyleFromId(QString()).has_value());

  // Nothing saved: Normal Dashes, and saving it changes nothing drawn.
  CHECK(savedHiddenEdgeStyle() == HiddenEdgeStyle::NormalDashes);
  CHECK(!saveHiddenEdgeStyle(HiddenEdgeStyle::NormalDashes));
  CHECK(told == 0);

  // Each other style: saved by its id, read back, the windows told once.
  int expected = 0;
  for (const HiddenEdgeStyle style :
       {HiddenEdgeStyle::WideDashes, HiddenEdgeStyle::CloseDashes, HiddenEdgeStyle::SolidLine}) {
    CHECK(saveHiddenEdgeStyle(style));
    ++expected;
    CHECK(QSettings().value(kKey).toString() == hiddenEdgeStyleId(style));
    CHECK(savedHiddenEdgeStyle() == style);
    CHECK(told == expected);
    CHECK(!saveHiddenEdgeStyle(style)); // no change
    CHECK(told == expected);
  }

  // An unknown id kept: Normal Dashes.
  QSettings().setValue(kKey, QStringLiteral("dotted"));
  CHECK(savedHiddenEdgeStyle() == HiddenEdgeStyle::NormalDashes);

  // Restore Defaults: Normal Dashes saved again, the windows told.
  QSettings().setValue(kKey, QStringLiteral("solid"));
  CHECK(savedHiddenEdgeStyle() == HiddenEdgeStyle::SolidLine);
  told = 0;
  CHECK(saveHiddenEdgeStyle(HiddenEdgeStyle::NormalDashes));
  CHECK(savedHiddenEdgeStyle() == HiddenEdgeStyle::NormalDashes);
  CHECK(told == 1);

  // Exported and imported with the preferences.
  CHECK(settingsGroupOf(kKey) == QStringLiteral("preferences"));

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
MITCAD_UNIT_TEST(hiddenEdgeStyleTests);
