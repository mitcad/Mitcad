// SPDX-License-Identifier: MIT
// Preferences › Display › Plane color and Preferences › Sketch ›
// Construction curve color (mitcad#4680, GitHub mitcad/Mitcad#1616;
// view/PlaneAndConstructionColors.hpp):
// - nothing saved: no colour of the user's own, the DatumPlane and the
//   SketchConstruction roles' colours shown and drawn, as before;
// - a dimmer plane colour and another construction colour saved and read
//   back as the next start reads them ("#rrggbb", opaque), every window
//   told once per change, nothing told when nothing changes; one setting
//   never changes the other;
// - a value that is not a colour, or the default colour itself, read as
//   none; the default saved (Restore Defaults) takes the key away and tells
//   the windows;
// - the plane's outline drawn from its fill: the fill's hue, a middle
//   lightness under a light fill's, readable on a light and a dark
//   background for grey fills from black to white;
// - the cursor's construction badge in the chosen colour, a picture of its
//   own for each colour.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QImage>
#include <QObject>
#include <QPixmap>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/Cursors.hpp"
#include "framework/Theme.hpp"
#include "view/PlaneAndConstructionColors.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "plane_construction_colors.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kPlaneKey = QStringLiteral("view/planeColor");
const QString kConstructionKey = QStringLiteral("sketch/constructionColor");

bool sameRgb(const std::optional<QColor>& color, const QColor& wanted) {
  return color.has_value() && color->rgb() == wanted.rgb();
}

// How many opaque pixels of `pixmap` are `color` (within 12 per channel).
int pixelsOf(const QPixmap& pixmap, const QColor& color) {
  const QImage image = pixmap.toImage().convertToFormat(QImage::Format_ARGB32);
  int count = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const QColor pixel = image.pixelColor(x, y);
      if (pixel.alpha() == 255 && std::abs(pixel.red() - color.red()) <= 12 &&
          std::abs(pixel.green() - color.green()) <= 12 && std::abs(pixel.blue() - color.blue()) <= 12) {
        ++count;
      }
    }
  }
  return count;
}

} // namespace

int planeConstructionColorsTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadPlaneConstructionColorsTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadPlaneConstructionColorsTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().remove(kPlaneKey);
  QSettings().remove(kConstructionKey);
  // The choices as an earlier test may have read them: none, as this scope.
  savePlaneColor(std::nullopt);
  saveConstructionCurveColor(std::nullopt);

  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&PlaneAndConstructionColorsNotifier::instance(), &PlaneAndConstructionColorsNotifier::changed,
                       [&told] { ++told; });

  // Nothing saved: the roles' colours, as before.
  CHECK(defaultPlaneColor().rgb() == viewColor(ColorRole::DatumPlane, false).rgb());
  CHECK(defaultConstructionCurveColor().rgb() == viewColor(ColorRole::SketchConstruction, false).rgb());
  CHECK(!loadPlaneColor(QSettings()).has_value());
  CHECK(!loadConstructionCurveColor(QSettings()).has_value());
  CHECK(!savedPlaneColor().has_value());
  CHECK(!savedConstructionCurveColor().has_value());
  CHECK(shownPlaneColor().rgb() == defaultPlaneColor().rgb());
  CHECK(constructionCurveColor().rgb() == defaultConstructionCurveColor().rgb());
  CHECK(!savePlaneColor(std::nullopt));
  CHECK(!savePlaneColor(defaultPlaneColor())); // the default is none
  CHECK(!saveConstructionCurveColor(defaultConstructionCurveColor()));
  CHECK(told == 0);
  CHECK(!QSettings().contains(kPlaneKey));
  CHECK(!QSettings().contains(kConstructionKey));
  CHECK(describeChosenColor(std::nullopt) == QStringLiteral("default"));

  // The reporter's dimmer planes: saved, told once, read back as the next
  // start reads them; the construction colour untouched.
  const QColor dim(0x50, 0x5a, 0x64);
  CHECK(savePlaneColor(dim));
  CHECK(told == 1);
  CHECK(QSettings().value(kPlaneKey).toString() == QStringLiteral("#505a64"));
  CHECK(sameRgb(savedPlaneColor(), dim));
  CHECK(sameRgb(loadPlaneColor(QSettings()), dim));
  CHECK(shownPlaneColor().rgb() == dim.rgb());
  CHECK(!savePlaneColor(dim)); // no change
  CHECK(told == 1);
  CHECK(!QSettings().contains(kConstructionKey));
  CHECK(!savedConstructionCurveColor().has_value());
  CHECK(describeChosenColor(savedPlaneColor()) == QStringLiteral("#505a64"));

  // The commenter's construction curves apart from the datums' orange.
  const QColor teal(0x20, 0xa0, 0xa0);
  CHECK(saveConstructionCurveColor(teal));
  CHECK(told == 2);
  CHECK(QSettings().value(kConstructionKey).toString() == QStringLiteral("#20a0a0"));
  CHECK(constructionCurveColor().rgb() == teal.rgb());
  CHECK(sameRgb(loadConstructionCurveColor(QSettings()), teal));
  CHECK(sameRgb(savedPlaneColor(), dim)); // the planes keep theirs

  // A see-through colour is kept opaque.
  CHECK(savePlaneColor(QColor(0x40, 0x40, 0x40, 0x80)));
  CHECK(savedPlaneColor()->alpha() == 255);
  CHECK(QSettings().value(kPlaneKey).toString() == QStringLiteral("#404040"));

  // Stored and read through a settings object of the caller's own.
  {
    QSettings settings;
    storeConstructionCurveColor(settings, QColor(0x10, 0x20, 0x30));
    CHECK(sameRgb(loadConstructionCurveColor(settings), QColor(0x10, 0x20, 0x30)));
    storeConstructionCurveColor(settings, defaultConstructionCurveColor());
    CHECK(!settings.contains(kConstructionKey));
    storeConstructionCurveColor(settings, teal);
  }

  // Values that are not one, or the default written by hand: none.
  QSettings().setValue(kPlaneKey, QStringLiteral("not a color"));
  CHECK(!loadPlaneColor(QSettings()).has_value());
  QSettings().setValue(kPlaneKey, defaultPlaneColor().name());
  CHECK(!loadPlaneColor(QSettings()).has_value());

  // The outline drawn from the fill: the fill's hue, a middle lightness,
  // darker than a light fill; grey fills from black to white give an
  // outline readable on a white and on a dark background.
  const QColor blue(0x60, 0x90, 0xf0);
  const QColor blueOutline = planeOutlineColor(blue);
  CHECK(std::abs(blueOutline.toHsl().hslHueF() - blue.toHsl().hslHueF()) < 0.01f);
  CHECK(blueOutline.toHsl().lightnessF() < blue.toHsl().lightnessF());
  for (const QColor& grey : {QColor(0, 0, 0), QColor(0x50, 0x50, 0x50), QColor(0x80, 0x80, 0x80),
                             QColor(0xd0, 0xd0, 0xd0), QColor(0xff, 0xff, 0xff)}) {
    const QColor outline = planeOutlineColor(grey);
    CHECK(outline.alpha() == 255);
    CHECK(outline.toHsl().lightnessF() >= 0.44f && outline.toHsl().lightnessF() <= 0.59f);
    CHECK(contrastRatio(outline, QColor(0xff, 0xff, 0xff)) >= 3.0);
    CHECK(contrastRatio(outline, QColor(0x20, 0x20, 0x20)) >= 3.0);
  }
  const QColor defaultOutline = planeOutlineColor(defaultPlaneColor());
  CHECK(defaultOutline.toHsl().lightnessF() < defaultPlaneColor().toHsl().lightnessF());

  // The cursor's construction badge (at ratio 2: a core of whole pixels) in
  // the chosen colour, the default's picture apart from it.
  const QPixmap tealBadge = precisionCursorPixmap(QStringLiteral("line"), 2.0, false, 1.0, false, true);
  CHECK(pixelsOf(tealBadge, teal) > 0);
  CHECK(pixelsOf(tealBadge, defaultConstructionCurveColor()) == 0);

  // Restore Defaults: none saved again, the keys taken away, the windows
  // told; the badge in the role's orange again.
  told = 0;
  CHECK(savePlaneColor(std::nullopt));
  CHECK(saveConstructionCurveColor(std::nullopt));
  CHECK(told == 2);
  CHECK(!QSettings().contains(kPlaneKey));
  CHECK(!QSettings().contains(kConstructionKey));
  CHECK(!savedPlaneColor().has_value());
  CHECK(constructionCurveColor().rgb() == defaultConstructionCurveColor().rgb());
  const QPixmap defaultBadge = precisionCursorPixmap(QStringLiteral("line"), 2.0, false, 1.0, false, true);
  CHECK(pixelsOf(defaultBadge, defaultConstructionCurveColor()) > 0);
  CHECK(pixelsOf(defaultBadge, teal) == 0);

  QObject::disconnect(counting);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(planeConstructionColorsTests);
