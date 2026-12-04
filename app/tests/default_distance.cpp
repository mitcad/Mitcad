// SPDX-License-Identifier: MIT
// Preferences › General › Default distance (mitcad#3245, GitHub
// mitcad/Mitcad#854): a length kept with its unit in the user's settings
// (panels/defaultDistance), read as the same length in designs of every
// unit; nothing kept, 0, or what is no positive length is Off; a field
// whose smallest value the distance is below keeps its own start.
#include "UnitTests.hpp"
#include "framework/DefaultDistance.hpp"

#include <cmath>
#include <cstdio>
#include <limits>
#include <optional>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "default_distance.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(const std::optional<double>& value, double expected) {
  return value && std::abs(*value - expected) < 1e-9;
}

const QString kKey = QStringLiteral("panels/defaultDistance");

void readTests() {
  // A length with a unit of the table, or a bare number in the unit given.
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("5 mm"), QStringLiteral("mm")), 5.0));
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral(" 0.5 in "), QStringLiteral("mm")), 12.7));
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("2"), QStringLiteral("in")), 50.8));
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("1.5 cm"), QStringLiteral("mm")), 15.0));
  // Zero is Off, read as 0.
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("0"), QStringLiteral("mm")), 0.0));
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("0 in"), QStringLiteral("mm")), 0.0));
  // What is no default distance.
  CHECK(!mitcad::defaultDistanceFrom(QStringLiteral("-5 mm"), QStringLiteral("mm")));
  CHECK(!mitcad::defaultDistanceFrom(QStringLiteral("d1 * 2"), QStringLiteral("mm")));
  CHECK(!mitcad::defaultDistanceFrom(QStringLiteral("5 parsecs"), QStringLiteral("mm")));
  CHECK(!mitcad::defaultDistanceFrom(QStringLiteral("five"), QStringLiteral("mm")));
  CHECK(!mitcad::defaultDistanceFrom(QString(), QStringLiteral("mm")));
  CHECK(!mitcad::defaultDistanceFrom(QStringLiteral("200 m"), QStringLiteral("mm")));
  CHECK(near(mitcad::defaultDistanceFrom(QStringLiteral("100 m"), QStringLiteral("mm")),
             mitcad::kMaxDefaultDistanceMillimetres));

  // The text kept: the value in its unit, as short as keeps it; Off empty.
  CHECK(mitcad::defaultDistanceText(5.0, QStringLiteral("mm")) == QStringLiteral("5 mm"));
  CHECK(mitcad::defaultDistanceText(0.25, QStringLiteral("in")) == QStringLiteral("0.25 in"));
  CHECK(mitcad::defaultDistanceText(1.5, QStringLiteral("cm")) == QStringLiteral("1.5 cm"));
  CHECK(mitcad::defaultDistanceText(0.0, QStringLiteral("mm")).isEmpty());
  CHECK(mitcad::defaultDistanceText(-1.0, QStringLiteral("mm")).isEmpty());
  CHECK(mitcad::defaultDistanceText(std::numeric_limits<double>::quiet_NaN(), QStringLiteral("mm")).isEmpty());
}

void startTests() {
  const double none = -std::numeric_limits<double>::infinity();
  // The same length in the design's unit.
  CHECK(mitcad::defaultDistanceStart(12.7, QStringLiteral("mm"), none, false) == QStringLiteral("12.7 mm"));
  CHECK(mitcad::defaultDistanceStart(12.7, QStringLiteral("in"), none, false) == QStringLiteral("0.5 in"));
  CHECK(mitcad::defaultDistanceStart(5.0, QStringLiteral("in"), none, false) == QStringLiteral("0.196850394 in"));
  CHECK(mitcad::defaultDistanceStart(15.0, QStringLiteral("cm"), none, false) == QStringLiteral("1.5 cm"));
  // Off: the field's own start.
  CHECK(mitcad::defaultDistanceStart(std::nullopt, QStringLiteral("mm"), none, false).isEmpty());
  CHECK(mitcad::defaultDistanceStart(0.0, QStringLiteral("mm"), none, false).isEmpty());
  // A field above 0 (a chamfer's distance) takes a positive distance; one
  // whose smallest value the distance is below keeps its own start.
  CHECK(mitcad::defaultDistanceStart(2.0, QStringLiteral("mm"), 0.0, true) == QStringLiteral("2 mm"));
  CHECK(mitcad::defaultDistanceStart(2.0, QStringLiteral("mm"), 3.0, false).isEmpty());
  CHECK(mitcad::defaultDistanceStart(3.0, QStringLiteral("mm"), 3.0, true).isEmpty());
  CHECK(mitcad::defaultDistanceStart(3.0, QStringLiteral("mm"), 3.0, false) == QStringLiteral("3 mm"));
}

void storeTests() {
  QSettings().remove(kKey);
  // Nothing kept: Off.
  CHECK(mitcad::savedDefaultDistanceText().isEmpty());
  CHECK(!mitcad::savedDefaultDistance());
  CHECK(!mitcad::saveDefaultDistance(0.0, QStringLiteral("mm")));

  // Kept with its unit, read back as the same length.
  CHECK(mitcad::saveDefaultDistance(0.5, QStringLiteral("in")));
  CHECK(QSettings().value(kKey).toString() == QStringLiteral("0.5 in"));
  CHECK(mitcad::savedDefaultDistanceText() == QStringLiteral("0.5 in"));
  CHECK(near(mitcad::savedDefaultDistance(), 12.7));
  CHECK(!mitcad::saveDefaultDistance(0.5, QStringLiteral("in")));
  CHECK(mitcad::saveDefaultDistance(7.0, QStringLiteral("mm")));
  CHECK(near(mitcad::savedDefaultDistance(), 7.0));

  // 0 removes it: Off, as a fresh install.
  CHECK(mitcad::saveDefaultDistance(0.0, QStringLiteral("mm")));
  CHECK(!QSettings().contains(kKey));
  CHECK(!mitcad::savedDefaultDistance());

  // What is kept but is no default distance is Off.
  QSettings().setValue(kKey, QStringLiteral("0 mm"));
  CHECK(!mitcad::savedDefaultDistance());
  QSettings().setValue(kKey, QStringLiteral("-3 mm"));
  CHECK(!mitcad::savedDefaultDistance());
  QSettings().setValue(kKey, QStringLiteral("width / 2"));
  CHECK(!mitcad::savedDefaultDistance());
  // A bare number kept by hand is in mm.
  QSettings().setValue(kKey, QStringLiteral("4"));
  CHECK(near(mitcad::savedDefaultDistance(), 4.0));
  QSettings().remove(kKey);
}

} // namespace

int defaultDistanceTests() {
  failures = 0;
  readTests();
  startTests();

  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadDefaultDistanceTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadDefaultDistanceTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  storeTests();
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(defaultDistanceTests);
