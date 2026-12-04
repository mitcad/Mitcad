// SPDX-License-Identifier: MIT
// Preferences › Display › Default transparency (mitcad#3250, GitHub
// mitcad/Mitcad#898; view/TransparencyPreference.hpp):
// - nothing saved: 75 %, the level Transparent always had;
// - 5 % and 95 % saved and read back as the next start reads them, every
//   window told once per change with the level, nothing told when nothing
//   changes;
// - a value outside 5 to 95 bounded to it, whether chosen or kept in the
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

#include "view/TransparencyPreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "transparency_level.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/transparency");

} // namespace

int transparencyLevelTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.81.0-rc1 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTransparencyLevelTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadTransparencyLevelTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The setting as it was, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);
  std::vector<int> told;
  const QMetaObject::Connection counting =
      QObject::connect(&TransparencyNotifier::instance(), &TransparencyNotifier::changed,
                       [&told](int percent) { told.push_back(percent); });

  // The range and the default.
  CHECK(kMinTransparency == 5);
  CHECK(kMaxTransparency == 95);
  CHECK(kDefaultTransparency == 75);
  CHECK(boundedTransparency(0) == 5);
  CHECK(boundedTransparency(5) == 5);
  CHECK(boundedTransparency(60) == 60);
  CHECK(boundedTransparency(95) == 95);
  CHECK(boundedTransparency(120) == 95);

  // Nothing saved: 75 %, and saving it changes nothing drawn.
  CHECK(savedTransparency() == 75);
  CHECK(!saveTransparency(75));
  CHECK(told.empty());

  // 95 %: saved, read back, the windows told once with it.
  CHECK(saveTransparency(95));
  CHECK(QSettings().value(kKey).toInt() == 95);
  CHECK(savedTransparency() == 95);
  CHECK(told.size() == 1 && told.back() == 95);
  CHECK(!saveTransparency(95)); // no change
  CHECK(told.size() == 1);

  // 5 %: the other end.
  CHECK(saveTransparency(5));
  CHECK(savedTransparency() == 5);
  CHECK(told.size() == 2 && told.back() == 5);

  // Outside the range: bounded, so below 5 % is no change from 5 %.
  CHECK(!saveTransparency(1));
  CHECK(told.size() == 2);
  CHECK(saveTransparency(150));
  CHECK(QSettings().value(kKey).toInt() == 95);
  CHECK(told.size() == 3 && told.back() == 95);

  // Kept outside the range or as no number: read bounded, or as the default.
  QSettings().setValue(kKey, 200);
  CHECK(savedTransparency() == 95);
  QSettings().setValue(kKey, -3);
  CHECK(savedTransparency() == 5);
  QSettings().setValue(kKey, QStringLiteral("faint"));
  CHECK(savedTransparency() == 75);

  // Restore Defaults: 75 % saved again, the windows told.
  QSettings().setValue(kKey, 40);
  CHECK(savedTransparency() == 40);
  told.clear();
  CHECK(saveTransparency(kDefaultTransparency));
  CHECK(savedTransparency() == 75);
  CHECK(told.size() == 1 && told.back() == 75);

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
MITCAD_UNIT_TEST(transparencyLevelTests);
