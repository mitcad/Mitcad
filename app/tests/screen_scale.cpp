// SPDX-License-Identifier: MIT
// View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691): what the
// zoom computes before it moves the camera.
// - The system's density: physical dots per inch times the device pixel
//   ratio over 25.4; a size the system does not report (0, no number, a
//   nonsense one) is the nominal 96 dots per inch.
// - A calibration: the nominal 100 mm line drawn at N device pixels that a
//   ruler measures L mm gives N / L device pixels per mm; a length outside
//   10..1000 mm gives none.
// - The calibrations kept per screen key (name and geometry): a screen
//   without one (the window moved to another screen) takes the system's;
//   saved as one setting, read back, none removing the setting, an unchanged
//   save reporting no change, entries that are no density left out; the
//   settings transfer carries the setting with Preferences.
// - The scale typed as the Drawing workspace's field takes it: 1:1, 2:1,
//   1:2, 1:1,5 (shown 1:1.5); anything else refused.
// - The view's height at the scale: its device pixels over the density over
//   the scale; a 245 mm line then spans 245 mm on the screen at 1:1, twice
//   as long at 2:1 and half at 1:2.
#include "UnitTests.hpp"
#include "framework/SettingsTransfer.hpp"
#include "view/ScreenScale.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QCoreApplication>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "screen_scale.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

bool nearly(const std::optional<double>& a, double b, double tolerance = 1e-9) {
  return a.has_value() && nearly(*a, b, tolerance);
}

// The settings of a test of its own (the application's QSettings), put back
// as they were when it ends.
class OwnSettings {
public:
  explicit OwnSettings(const QString& path)
      : m_organization(QCoreApplication::organizationName()), m_application(QCoreApplication::applicationName()),
        m_format(QSettings::defaultFormat()) {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadScreenScaleTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadScreenScaleTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, path);
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  ~OwnSettings() {
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    QCoreApplication::setOrganizationName(m_organization);
    QCoreApplication::setApplicationName(m_application);
    QSettings::setDefaultFormat(m_format);
  }
  OwnSettings(const OwnSettings&) = delete;
  OwnSettings& operator=(const OwnSettings&) = delete;

private:
  QString m_organization;
  QString m_application;
  QSettings::Format m_format;
};

} // namespace

int screenScaleTests() {
  using namespace mitcad;
  const double nominal = 96.0 / 25.4;

  // The screen's key: its name and geometry, the geometry alone without a
  // name.
  CHECK(screenKey(QStringLiteral("DP-1"), QRect(0, 0, 2560, 1440)) == QStringLiteral("DP-1 at 0,0 2560x1440"));
  CHECK(screenKey(QStringLiteral(" "), QRect(-1920, 0, 1920, 1080)) == QStringLiteral("-1920,0 1920x1080"));
  CHECK(screenKey(QStringLiteral("DP-1"), QRect(0, 0, 2560, 1440)) !=
        screenKey(QStringLiteral("DP-1"), QRect(2560, 0, 2560, 1440)));

  // The system's density.
  CHECK(nearly(systemPixelsPerMm(96.0, 1.0), nominal));
  CHECK(nearly(systemPixelsPerMm(96.0, 2.0), 2.0 * nominal));
  CHECK(nearly(systemPixelsPerMm(163.0, 1.5), 163.0 * 1.5 / 25.4));
  CHECK(nearly(systemPixelsPerMm(0.0, 1.0), nominal));
  CHECK(nearly(systemPixelsPerMm(0.0, 2.0), 2.0 * nominal));
  CHECK(nearly(systemPixelsPerMm(std::nan(""), 1.0), nominal));
  CHECK(nearly(systemPixelsPerMm(1.0e6, 1.0), nominal));
  CHECK(nearly(systemPixelsPerMm(96.0, 0.0), nominal)); // no ratio: 1

  // A calibration: the line drawn at the density used, measured.
  CHECK(nearly(calibratedPixelsPerMm(378.0, 100.0), 3.78));
  CHECK(nearly(calibratedPixelsPerMm(378.0, 200.0), 1.89));
  CHECK(nearly(calibratedPixelsPerMm(378.0, 94.5), 4.0));
  CHECK(!calibratedPixelsPerMm(378.0, 5.0));
  CHECK(!calibratedPixelsPerMm(378.0, 2000.0));
  CHECK(!calibratedPixelsPerMm(0.0, 100.0));
  CHECK(!calibratedPixelsPerMm(378.0, std::nan("")));
  CHECK(!calibratedPixelsPerMm(20000.0, 10.0)); // 2000 px/mm: no screen's

  // Kept per screen: the screen calibrated takes it, another the system's
  // (a window moved to another screen uses that screen's calibration).
  const QString left = screenKey(QStringLiteral("DP-1"), QRect(0, 0, 2560, 1440));
  const QString right = screenKey(QStringLiteral("DP-2"), QRect(2560, 0, 1920, 1080));
  ScreenCalibrations calibrations;
  calibrations.set(left, 6.25);
  calibrations.set(right, 1000.0); // no screen's: not set
  calibrations.set(QString(), 4.0); // no key: not set
  CHECK(nearly(calibrations.of(left), 6.25));
  CHECK(!calibrations.of(right));
  const ScreenDensity onLeft = screenDensity(calibrations, left, nominal);
  CHECK(onLeft.calibrated && nearly(onLeft.pixelsPerMm, 6.25) && onLeft.source() == QStringLiteral("calibrated"));
  const ScreenDensity onRight = screenDensity(calibrations, right, nominal);
  CHECK(!onRight.calibrated && nearly(onRight.pixelsPerMm, nominal) && onRight.source() == QStringLiteral("system"));
  calibrations.set(right, 3.5);
  CHECK(nearly(screenDensity(calibrations, right, nominal).pixelsPerMm, 3.5));
  CHECK(nearly(screenDensity(calibrations, left, nominal).pixelsPerMm, 6.25));
  calibrations.clear(right);
  CHECK(!calibrations.of(right) && nearly(calibrations.of(left), 6.25));

  // Saved and read back; none removes the setting.
  {
    QTemporaryDir directory;
    CHECK(directory.isValid());
    OwnSettings own(directory.path());
    CHECK(savedScreenCalibrations() == ScreenCalibrations());
    CHECK(!saveScreenCalibrations(ScreenCalibrations())); // already so
    ScreenCalibrations two;
    two.set(left, 6.25);
    two.set(right, 3.5);
    CHECK(saveScreenCalibrations(two));
    CHECK(!saveScreenCalibrations(two)); // unchanged
    CHECK(savedScreenCalibrations() == two);
    CHECK(QSettings().contains(screenCalibrationsKey()));
    CHECK(two.describe().contains(QStringLiteral("DP-1 at 0,0 2560x1440 6.2500 px/mm")));
    // An entry that is no density is left out when read.
    QSettings().setValue(screenCalibrationsKey(),
                         QStringLiteral(R"({"DP-1 at 0,0 2560x1440": 6.25, "odd": "wide", "huge": 5000})"));
    ScreenCalibrations one;
    one.set(left, 6.25);
    CHECK(savedScreenCalibrations() == one);
    // Restore Defaults: none, the setting removed.
    CHECK(saveScreenCalibrations(ScreenCalibrations()));
    CHECK(!QSettings().contains(screenCalibrationsKey()));
    CHECK(savedScreenCalibrations().describe() == QStringLiteral("none"));
    // Something that is no JSON reads as none.
    QSettings().setValue(screenCalibrationsKey(), QStringLiteral("not json"));
    CHECK(savedScreenCalibrations() == ScreenCalibrations());
  }

  // Export Settings carries it with the preferences.
  CHECK(settingsGroupOf(screenCalibrationsKey()) == QStringLiteral("preferences"));

  // The scale typed.
  CHECK(zoomScale(QStringLiteral("1:1")) && nearly(zoomScale(QStringLiteral("1:1"))->ratio, 1.0) &&
        zoomScale(QStringLiteral("1:1"))->text == QStringLiteral("1:1"));
  CHECK(zoomScale(QStringLiteral("2:1")) && nearly(zoomScale(QStringLiteral("2:1"))->ratio, 2.0));
  CHECK(zoomScale(QStringLiteral("1:2")) && nearly(zoomScale(QStringLiteral("1:2"))->ratio, 0.5));
  CHECK(zoomScale(QStringLiteral(" 1 : 1,5 ")) && nearly(zoomScale(QStringLiteral(" 1 : 1,5 "))->ratio, 1.0 / 1.5) &&
        zoomScale(QStringLiteral(" 1 : 1,5 "))->text == QStringLiteral("1:1.5"));
  CHECK(!zoomScale(QStringLiteral("2")));
  CHECK(!zoomScale(QStringLiteral("0:1")));
  CHECK(!zoomScale(QStringLiteral("1:0")));
  CHECK(!zoomScale(QStringLiteral("one:one")));
  CHECK(!zoomScale(QString()));

  // The view's height at the scale, and a 245 mm line on the screen.
  const double density = 3.78;
  const double viewPixels = 945.0;
  CHECK(nearly(scaledViewHeight(viewPixels, density, 1.0), 250.0));
  CHECK(nearly(scaledViewHeight(viewPixels, density, 2.0), 125.0));
  CHECK(nearly(scaledViewHeight(viewPixels, density, 0.5), 500.0));
  for (const double scale : {1.0, 2.0, 0.5, 1.0 / 1.5}) {
    const std::optional<double> height = scaledViewHeight(viewPixels, density, scale);
    CHECK(height.has_value());
    if (height) {
      const double linePixels = 245.0 / *height * viewPixels;
      CHECK(nearly(linePixels / density, 245.0 * scale, 1e-9));
    }
  }
  CHECK(!scaledViewHeight(0.0, density, 1.0));
  CHECK(!scaledViewHeight(viewPixels, 0.0, 1.0));
  CHECK(!scaledViewHeight(viewPixels, density, 0.0));
  CHECK(!scaledViewHeight(viewPixels, density, std::nan("")));
  return failures;
}

MITCAD_UNIT_TEST(screenScaleTests);
