// SPDX-License-Identifier: MIT
#pragma once

// View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691;
// app/COMMANDS.md "Zoom to Scale"): the 3D view and the sketch editor zoomed
// so that one length unit of the design spans the typed scale times that
// length on the physical screen (1:1: a 245 mm line measures 245 mm with a
// ruler held to the screen). What it needs from the screen is its density,
// device pixels per millimeter:
//   - from the system: QScreen::physicalDotsPerInch (device-independent
//     dots) times the view's device pixel ratio, over 25.4;
//   - calibrated: a line drawn at a nominal 100 mm measured with a ruler
//     (Preferences › Display › Screen size › Calibrate…, or the Zoom to
//     Scale dialog's Calibrate Screen…), kept per screen (its name and
//     geometry) in the application's settings ("view/screenCalibrations",
//     one JSON object of screen keys and device pixels per mm), which Restore
//     Defaults clears and Export Settings carries.
// The camera then shows the view's height in device pixels over the density
// over the scale, in mm (in perspective at the target's depth).
//
// Plain Qt Core.

#include <optional>

#include <QMap>
#include <QRect>
#include <QString>

class QSettings;

namespace mitcad {

// The settings key of the calibrations.
QString screenCalibrationsKey();

// The densities kept: fewer or more device pixels per mm than these are no
// screen's (a system that reports no or a nonsense size).
constexpr double kLeastPixelsPerMm = 0.5;
constexpr double kMostPixelsPerMm = 100.0;
// What the system's density is taken as when it reports none: 96 dots per
// inch, the platforms' nominal one.
constexpr double kNominalDotsPerInch = 96.0;
// The line the calibration draws, mm (nominal), and the lengths it takes
// as measured.
constexpr double kCalibrationLineMm = 100.0;
constexpr double kLeastMeasuredMm = 10.0;
constexpr double kMostMeasuredMm = 1000.0;

// A screen's key in the calibrations: its name and geometry ("DP-1 at
// 0,0 2560x1440"); the geometry alone when it has no name.
QString screenKey(const QString& name, const QRect& geometry);

struct ScreenCalibrations {
  // Device pixels per mm by screen key.
  QMap<QString, double> pixelsPerMm;

  bool operator==(const ScreenCalibrations& other) const { return pixelsPerMm == other.pixelsPerMm; }
  bool operator!=(const ScreenCalibrations& other) const { return !(*this == other); }

  // The screen's calibrated density; nothing when it has none.
  std::optional<double> of(const QString& screen) const;
  // Sets it (a density outside kLeastPixelsPerMm..kMostPixelsPerMm sets
  // nothing); `clear` removes it.
  void set(const QString& screen, double density);
  void clear(const QString& screen);

  // The setting read: entries that are no density left out.
  static ScreenCalibrations load(const QSettings& settings);
  // None: the key removed.
  void save(QSettings& settings) const;
  // "DP-1 at 0,0 2560x1440 3.7795 px/mm; …", "none", for the log.
  QString describe() const;
};

// The application's calibrations (QSettings of the application).
ScreenCalibrations savedScreenCalibrations();
// Saves them; false when they were already so.
bool saveScreenCalibrations(const ScreenCalibrations& calibrations);

// The system's density of a screen: `physicalDotsPerInch` (device-
// independent dots, QScreen's) times `devicePixelRatio`, over 25.4; the
// nominal 96 dots per inch for a size the system does not report or that
// is no screen's.
double systemPixelsPerMm(double physicalDotsPerInch, double devicePixelRatio);

// The density a calibration measured: a line drawn `drawnPixels` device
// pixels long that measured `measuredMm`; nothing for a length outside
// kLeastMeasuredMm..kMostMeasuredMm or a density outside the kept range.
std::optional<double> calibratedPixelsPerMm(double drawnPixels, double measuredMm);

// The density a zoom uses on a screen, and where it comes from.
struct ScreenDensity {
  double pixelsPerMm = 0.0;
  bool calibrated = false;

  // "calibrated" or "system", for the log.
  QString source() const;
};
ScreenDensity screenDensity(const ScreenCalibrations& calibrations, const QString& screen, double systemDensity);

// A scale typed into the Zoom to Scale dialog, as the Drawing workspace's
// scale field takes it (mitcad#1169): "2:1", "1:2", "1:1,5"; `ratio` a / b,
// `text` as shown again ("1:1.5").
struct ZoomScale {
  double ratio = 1.0;
  QString text;
};
std::optional<ZoomScale> zoomScale(const QString& typed);

// The model height (mm) the view shows at `scale` on a screen of `density`
// device pixels per mm when it is `viewPixels` device pixels high: the
// view's physical height over the scale; nothing for a value that is no
// number or not positive.
std::optional<double> scaledViewHeight(double viewPixels, double density, double scale);

} // namespace mitcad
