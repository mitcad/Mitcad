// SPDX-License-Identifier: MIT
// Preferences › Display › Body edge color and Body edge width (mitcad#3839,
// GitHub mitcad/Mitcad#1235; view/BodyEdgeLook.hpp):
// - nothing saved: the Edge role's colour and Thin, the look the edges
//   always had, one device pixel wide at every pixel ratio;
// - a darker colour and a wider width saved and read back as the next start
//   reads them, every window told once per change, nothing told when
//   nothing changes;
// - an unknown width or a colour that is not one read as the default;
// - Medium and Thick in logical pixels, wider at a higher pixel ratio, and
//   narrower than the thinnest selected edge (3 logical pixels);
// - the defaults saved again (Restore Defaults) tell the windows.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>
#include <utility>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/Theme.hpp"
#include "view/BodyEdgeLook.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "body_edge_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kColorKey = QStringLiteral("view/bodyEdgeColor");
const QString kWidthKey = QStringLiteral("view/bodyEdgeWidth");

} // namespace

int bodyEdgeLookTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have (QSettings' Windows registry keeps
  // nothing without an organization).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadBodyEdgeLookTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadBodyEdgeLookTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  const QVariant colorBefore = QSettings().value(kColorKey);
  const QVariant widthBefore = QSettings().value(kWidthKey);
  QSettings().remove(kColorKey);
  QSettings().remove(kWidthKey);

  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BodyEdgeLookNotifier::instance(), &BodyEdgeLookNotifier::changed, [&told] { ++told; });

  // The ids and back.
  CHECK(bodyEdgeWidthId(BodyEdgeWidth::Thin) == QStringLiteral("thin"));
  CHECK(bodyEdgeWidthId(BodyEdgeWidth::Medium) == QStringLiteral("medium"));
  CHECK(bodyEdgeWidthId(BodyEdgeWidth::Thick) == QStringLiteral("thick"));
  for (const BodyEdgeWidth width : {BodyEdgeWidth::Thin, BodyEdgeWidth::Medium, BodyEdgeWidth::Thick}) {
    CHECK(bodyEdgeWidthFromId(bodyEdgeWidthId(width)) == width);
  }
  CHECK(!bodyEdgeWidthFromId(QStringLiteral("huge")).has_value());
  CHECK(!bodyEdgeWidthFromId(QString()).has_value());

  // Nothing saved: the look the edges always had.
  const BodyEdgeLook defaults = savedBodyEdgeLook();
  CHECK(defaults.color.rgb() == viewColor(ColorRole::Edge, false).rgb());
  CHECK(defaults.width == BodyEdgeWidth::Thin);
  CHECK(defaults.isDefault());
  CHECK(!saveBodyEdgeLook(BodyEdgeLook()));
  CHECK(told == 0);

  // The widths: Thin one device pixel at every ratio (the width before);
  // Medium and Thick in logical pixels, each wider than the one before and
  // narrower than the thinnest selected edge.
  for (const double ratio : {1.0, 1.25, 2.0}) {
    CHECK(bodyEdgeDevicePixels(BodyEdgeWidth::Thin, ratio) == 1.0);
    CHECK(bodyEdgeDevicePixels(BodyEdgeWidth::Medium, ratio) == 1.5 * ratio);
    CHECK(bodyEdgeDevicePixels(BodyEdgeWidth::Thick, ratio) == 2.0 * ratio);
    CHECK(bodyEdgeDevicePixels(BodyEdgeWidth::Thick, ratio) < 3.0 * ratio);
  }
  CHECK(bodyEdgeDevicePixels(BodyEdgeWidth::Medium, 0.0) == 1.5); // no ratio known yet

  // A darker colour and a thicker width, as the reporter wanted: saved,
  // told once, read back as the next start reads them.
  BodyEdgeLook darker;
  darker.color = QColor(0x20, 0x20, 0x20);
  darker.width = BodyEdgeWidth::Thick;
  CHECK(!darker.isDefault());
  CHECK(saveBodyEdgeLook(darker));
  CHECK(told == 1);
  CHECK(QSettings().value(kColorKey).toString() == QStringLiteral("#202020"));
  CHECK(QSettings().value(kWidthKey).toString() == QStringLiteral("thick"));
  CHECK(savedBodyEdgeLook() == darker);
  CHECK(!saveBodyEdgeLook(darker)); // no change
  CHECK(told == 1);
  CHECK(darker.describe() == QStringLiteral("color #202020, width thick"));

  // A see-through colour is kept opaque.
  BodyEdgeLook seeThrough = darker;
  seeThrough.color = QColor(0x40, 0x40, 0x40, 0x80);
  CHECK(saveBodyEdgeLook(seeThrough));
  CHECK(savedBodyEdgeLook().color.alpha() == 255);
  CHECK(savedBodyEdgeLook().color.rgb() == QColor(0x40, 0x40, 0x40).rgb());

  // Values that are not one: the defaults.
  QSettings().setValue(kColorKey, QStringLiteral("not a color"));
  QSettings().setValue(kWidthKey, QStringLiteral("huge"));
  CHECK(savedBodyEdgeLook().isDefault());

  // Restore Defaults: the defaults saved again, the windows told.
  CHECK(saveBodyEdgeLook(darker));
  told = 0;
  CHECK(saveBodyEdgeLook(BodyEdgeLook()));
  CHECK(savedBodyEdgeLook().isDefault());
  CHECK(told == 1);

  QObject::disconnect(counting);
  for (const auto& [key, before] : {std::pair{kColorKey, colorBefore}, std::pair{kWidthKey, widthBefore}}) {
    if (before.isValid()) {
      QSettings().setValue(key, before);
    } else {
      QSettings().remove(key);
    }
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(bodyEdgeLookTests);
