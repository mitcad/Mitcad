// SPDX-License-Identifier: MIT
// Preferences › Display › Light sources (mitcad#4698, GitHub
// mitcad/Mitcad#1630; view/ViewLighting.hpp, view/LightingPreview.hpp):
// - the angles in the camera's frame (0° from the viewer, positive from the
//   right and from above) and the colors in linear light;
// - the reported washout: the one key light (before mitcad#4698) gave a
//   face turned to it 109 % of white with the ambient light OCCT's
//   materials reflect a quarter of, and the material's highlight 99 % more
//   on the faces near its half-way vector;
// - the balanced defaults: no face seen from the camera lit over 95 % or
//   under the ambient 30 %, an isometric box's three faces at least 14 %
//   apart, the highlight 65 % of the old one and the faces washed out to
//   white under half as many, and a box orbited through side-on views never
//   washed out;
// - the bodies' weaker neutral highlight (mitcad#4846, kBodySpecular): the
//   face at the Main light's half-way vector, which the material's own
//   highlight (kBrassSpecular) still washed out to white, under 0.9 of
//   white in the body color in the light theme and the dark one, a face
//   turned 5° from it apart from it, no face the camera sees washed out;
// - each light's on/off, intensity and color, and the ambient light's,
//   change the light that reaches a face;
// - nothing saved (older settings) reads as the defaults; a change saved,
//   read back, the windows told once; values out of range bounded, ones
//   that are no value of their kind the defaults; Restore Defaults;
// - the Preview: a light turned off darkens the sphere where it fell, no
//   light at all leaves it black, the box's faces differ.
#include "UnitTests.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>

#include <QColor>
#include <QCoreApplication>
#include <QImage>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "view/LightingPreview.hpp"
#include "view/ViewLighting.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_lighting.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

bool approx(double a, double b, double tolerance = 1e-6) { return std::abs(a - b) <= tolerance; }

double gray(const LinearRgb& light) { return (light.red + light.green + light.blue) / 3.0; }

double maxChannel(const LinearRgb& light) { return std::max({light.red, light.green, light.blue}); }

// A normal turned about the vertical axis by `yaw` and then tipped towards
// the viewer by `pitch` (degrees): a box orbited, seen from a camera above.
std::array<double, 3> turned(const std::array<double, 3>& normal, double yaw, double pitch) {
  const double y = yaw * 3.14159265358979323846 / 180.0;
  const double p = pitch * 3.14159265358979323846 / 180.0;
  const double x1 = normal[0] * std::cos(y) + normal[2] * std::sin(y);
  const double z1 = -normal[0] * std::sin(y) + normal[2] * std::cos(y);
  const double y2 = normal[1] * std::cos(p) - z1 * std::sin(p);
  const double z2 = normal[1] * std::sin(p) + z1 * std::cos(p);
  return {x1, y2, z2};
}

int brightness(QRgb pixel) { return qRed(pixel) + qGreen(pixel) + qBlue(pixel); }

} // namespace

int viewLightingTests() {
  failures = 0;
  // A settings scope of the test's own, as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadViewLightingTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadViewLightingTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().remove(QStringLiteral("view/lights"));

  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&ViewLightingNotifier::instance(), &ViewLightingNotifier::changed, [&told] { ++told; });

  // The camera's frame: x to the right, y up, z towards the viewer.
  const std::array<double, 3> front = lightSource(0, 0);
  CHECK(approx(front[0], 0.0) && approx(front[1], 0.0) && approx(front[2], 1.0));
  const std::array<double, 3> right = lightSource(90, 0);
  CHECK(approx(right[0], 1.0) && approx(right[1], 0.0) && approx(right[2], 0.0));
  const std::array<double, 3> above = lightSource(0, 90);
  CHECK(approx(above[0], 0.0) && approx(above[1], 1.0) && approx(above[2], 0.0));
  const std::array<double, 3> behind = lightSource(180, 0);
  CHECK(approx(behind[2], -1.0));

  // Colors in linear light: white at 100 % is 1, a share of it scaled.
  CHECK(approx(linearFromSrgb(1.0), 1.0) && approx(linearFromSrgb(0.0), 0.0));
  CHECK(approx(srgbFromLinear(linearFromSrgb(0.5)), 0.5, 1e-9));
  const LinearRgb white = lightColor(QColor(Qt::white), 100, 1.0);
  CHECK(approx(white.red, 1.0) && approx(white.green, 1.0) && approx(white.blue, 1.0));
  CHECK(approx(lightColor(QColor(Qt::white), 50, 0.75).green, 0.375));
  CHECK(approx(lightColor(QColor(Qt::white), 50, 0.0).green, 0.0));

  // The reported washout: one white key light at full strength from the
  // upper left with an ambient light of 0.35, as the view had before, of
  // which OCCT's materials reflect a quarter (kAmbientReflectance): 0.0875
  // of a body's color, added by hand (the intensities are whole percents).
  ViewLighting before = ViewLighting::defaults();
  before.light(ViewLightRole::Main).horizontal = -17;
  before.light(ViewLightRole::Main).vertical = 26;
  before.light(ViewLightRole::Main).intensity = 100;
  before.light(ViewLightRole::Back).on = false;
  before.light(ViewLightRole::Fill).on = false;
  before.ambientIntensity = 0;
  const double beforeAmbient = 0.35 * kAmbientReflectance;
  CHECK(approx(beforeAmbient, 0.0875));
  const std::array<double, 3> facingKey = lightSource(-17, 26);
  CHECK(approx(gray(lightReaching(before, facingKey)) + beforeAmbient, 1.0875));
  // A body's face as the view draws it, each channel: its color
  // (ColorRole::Body in linear light) times the light, and its material's
  // highlight (`specular` at kBodyShininess) over it, at Brightness in
  // Dark's `scale`; `drawn` the brightest channel. Before mitcad#4846 the
  // highlight was OCCT's default material's (kBrassSpecular).
  const std::array<double, 3> bodyColor = {0.70, 0.74, 0.80};
  const auto channels = [&bodyColor](const ViewLighting& lighting, const std::array<double, 3>& normal,
                                     double ambientAdded, const std::array<double, 3>& specular,
                                     double scale) {
    const LinearRgb light = lightReaching(lighting, normal, scale);
    const LinearRgb shine = highlightReaching(lighting, normal, kBodyShininess, scale);
    return std::array<double, 3>{bodyColor[0] * (light.red + ambientAdded) + specular[0] * shine.red,
                                 bodyColor[1] * (light.green + ambientAdded) + specular[1] * shine.green,
                                 bodyColor[2] * (light.blue + ambientAdded) + specular[2] * shine.blue};
  };
  const auto drawnWith = [&channels](const ViewLighting& lighting, const std::array<double, 3>& normal,
                                     double ambientAdded, const std::array<double, 3>& specular) {
    const std::array<double, 3> c = channels(lighting, normal, ambientAdded, specular, 1.0);
    return std::max({c[0], c[1], c[2]});
  };
  const auto drawn = [&drawnWith](const ViewLighting& lighting, const std::array<double, 3>& normal,
                                  double ambientAdded) {
    return drawnWith(lighting, normal, ambientAdded, kBodySpecular);
  };
  const auto drawnBefore = [&drawnWith](const ViewLighting& lighting, const std::array<double, 3>& normal,
                                        double ambientAdded) {
    return drawnWith(lighting, normal, ambientAdded, kBrassSpecular);
  };
  // The face turned to the half-way vector between the key light and the
  // viewer: the full highlight over 105 % of light, white as a whole.
  const auto halfWay = [](const std::array<double, 3>& source) {
    const double z = source[2] + 1.0;
    const double length = std::sqrt(source[0] * source[0] + source[1] * source[1] + z * z);
    return std::array<double, 3>{source[0] / length, source[1] / length, z / length};
  };
  const std::array<double, 3> keyHalfWay = halfWay(facingKey);
  CHECK(approx(gray(highlightReaching(before, keyHalfWay, kBodyShininess)), 1.0, 1e-6));
  CHECK(gray(lightReaching(before, keyHalfWay)) + beforeAmbient > 1.04);
  CHECK(drawnBefore(before, keyHalfWay, beforeAmbient) > 1.7);

  // The defaults.
  const ViewLighting defaults = ViewLighting::defaults();
  CHECK(defaults.isDefault());
  CHECK(defaults.light(ViewLightRole::Main).on && defaults.light(ViewLightRole::Main).horizontal == -45 &&
        defaults.light(ViewLightRole::Main).vertical == 30 && defaults.light(ViewLightRole::Main).intensity == 65);
  CHECK(defaults.light(ViewLightRole::Back).on && defaults.light(ViewLightRole::Back).horizontal == 165 &&
        defaults.light(ViewLightRole::Back).vertical == 40 && defaults.light(ViewLightRole::Back).intensity == 30);
  CHECK(defaults.light(ViewLightRole::Fill).on && defaults.light(ViewLightRole::Fill).horizontal == 60 &&
        defaults.light(ViewLightRole::Fill).vertical == -10 && defaults.light(ViewLightRole::Fill).intensity == 25);
  CHECK(defaults.ambientIntensity == 30);
  for (const DirectionalViewLight& light : defaults.lights) {
    CHECK(light.color.rgb() == QColor(Qt::white).rgb()); // neutral
  }
  CHECK(defaults.ambientColor.rgb() == QColor(Qt::white).rgb());
  CHECK(defaults.describe() == QStringLiteral("main on -45° 30° #ffffff 65%, back on 165° 40° "
                                              "#ffffff 30%, fill on 60° -10° #ffffff 25%, ambient "
                                              "#ffffff 30%"));

  // Balanced: every face the camera sees takes at most 95 % of white and at
  // least the ambient 30 %, whichever way it faces.
  double most = 0.0;
  double least = 10.0;
  for (int a = 0; a < 360; a += 3) {
    for (int e = -87; e <= 87; e += 3) {
      const std::array<double, 3> normal = lightSource(a, e);
      if (normal[2] <= 0.0) {
        continue;
      }
      const LinearRgb light = lightReaching(defaults, normal);
      most = std::max(most, maxChannel(light));
      least = std::min(least, gray(light));
    }
  }
  CHECK(most <= 0.951);
  CHECK(least >= 0.30 - 1e-6);
  // An isometric box: top, right and left faces apart.
  const std::array<double, 3> top = {0.0, 0.816497, 0.57735};
  const std::array<double, 3> rightFace = {0.707107, -0.408248, 0.57735};
  const std::array<double, 3> leftFace = {-0.707107, -0.408248, 0.57735};
  const double topLight = gray(lightReaching(defaults, top));
  const double rightLight = gray(lightReaching(defaults, rightFace));
  const double leftLight = gray(lightReaching(defaults, leftFace));
  CHECK(std::abs(topLight - rightLight) >= 0.14);
  CHECK(std::abs(topLight - leftLight) >= 0.14);
  CHECK(std::abs(leftLight - rightLight) >= 0.13);
  CHECK(topLight > leftLight && leftLight > rightLight); // lit from the upper left
  // Before, the top took 94 % and the right face 22 %; the defaults 86 % and
  // 54 %, the left face 59 % and now 68 %.
  CHECK(approx(gray(lightReaching(before, top)) + beforeAmbient, 0.94, 0.01));
  CHECK(approx(gray(lightReaching(before, rightFace)) + beforeAmbient, 0.22, 0.01));
  CHECK(approx(gray(lightReaching(before, leftFace)) + beforeAmbient, 0.59, 0.01));
  CHECK(approx(topLight, 0.86, 0.01) && approx(leftLight, 0.68, 0.01) && approx(rightLight, 0.54, 0.01));
  // The highlight: the Main light's on the face at its half-way vector is
  // 65 % of the old key light's. With the material's own highlight
  // (kBrassSpecular, mitcad#4698) the face still took more than white there,
  // far less than before, and faces washed out to white were under half as
  // many; with the bodies' neutral one (kBodySpecular, mitcad#4846) none.
  const std::array<double, 3> mainHalfWay = halfWay(lightSource(-45, 30));
  CHECK(approx(gray(highlightReaching(defaults, mainHalfWay, kBodyShininess)), 0.65, 0.01));
  CHECK(drawnBefore(defaults, mainHalfWay, 0.0) > 1.0);
  CHECK(drawnBefore(defaults, mainHalfWay, 0.0) < drawnBefore(before, keyHalfWay, beforeAmbient) - 0.4);
  {
    double seen = 0.0;
    double washed = 0.0;
    double washedBrass = 0.0;
    double washedBefore = 0.0;
    double brightest = 0.0;
    for (int a = -180; a < 180; ++a) {
      for (int e = -89; e < 90; ++e) {
        const std::array<double, 3> normal = lightSource(a, e);
        if (normal[2] <= 0.0) {
          continue;
        }
        const double weight = std::cos(e * 3.14159265358979323846 / 180.0);
        seen += weight;
        washed += drawn(defaults, normal, 0.0) > 1.0 ? weight : 0.0;
        washedBrass += drawnBefore(defaults, normal, 0.0) > 1.0 ? weight : 0.0;
        washedBefore += drawnBefore(before, normal, beforeAmbient) > 1.0 ? weight : 0.0;
        brightest = std::max(brightest, drawn(defaults, normal, 0.0));
      }
    }
    CHECK(washedBefore / seen > 0.015);
    CHECK(washedBrass / seen > 0.0);
    CHECK(washedBrass / seen < 0.5 * washedBefore / seen);
    CHECK(washed == 0.0);
    CHECK(brightest < 0.9);
  }
  // The bodies' weaker neutral highlight (mitcad#4846): neutral, a quarter
  // of white. With the material's own highlight the face at the Main
  // light's half-way vector was white in every channel in the light theme
  // (1.28, 1.29, 1.25), and so was a face up to about 7° from it: a 5° step
  // of a small relief on it did not show. With the neutral one the face
  // takes 0.80, 0.84 and 0.89 of white, 0.60 to 0.67 in the dark theme
  // (Brightness in Dark's default 75 %), and the 5° step stays at least 6
  // apart in 8-bit sRGB (the color distance of the UI tests; 11 and 9).
  CHECK(kBodySpecular[0] == kBodySpecular[1] && kBodySpecular[1] == kBodySpecular[2]);
  CHECK(approx(kBodySpecular[0], 0.25));
  {
    // The normal tipped by `degrees` about the camera's x axis.
    const auto tipped = [](const std::array<double, 3>& normal, double degrees) {
      const double t = degrees * 3.14159265358979323846 / 180.0;
      return std::array<double, 3>{normal[0], normal[1] * std::cos(t) - normal[2] * std::sin(t),
                                   normal[1] * std::sin(t) + normal[2] * std::cos(t)};
    };
    // The color distance of two faces as the view shows them (8-bit sRGB).
    const auto apart = [](const std::array<double, 3>& a, const std::array<double, 3>& b) {
      double sum = 0.0;
      for (std::size_t i = 0; i < 3; ++i) {
        const double d = 255.0 * (srgbFromLinear(a[i]) - srgbFromLinear(b[i]));
        sum += d * d;
      }
      return std::sqrt(sum);
    };
    const std::array<double, 3> step = tipped(mainHalfWay, 5.0);
    const std::array<double, 3> was = channels(defaults, mainHalfWay, 0.0, kBrassSpecular, 1.0);
    CHECK(std::min({was[0], was[1], was[2]}) > 1.2);
    CHECK(apart(was, channels(defaults, step, 0.0, kBrassSpecular, 1.0)) < 1.0);
    for (const double scale : {1.0, 0.75}) {
      const std::array<double, 3> face = channels(defaults, mainHalfWay, 0.0, kBodySpecular, scale);
      CHECK(std::max({face[0], face[1], face[2]}) < 0.9 * scale + 1e-9);
      CHECK(face[2] > face[0]); // the body's own blue-gray, not the highlight's
      CHECK(apart(face, channels(defaults, step, 0.0, kBodySpecular, scale)) >= 6.0);
    }
  }
  // A box orbited through side-on views (camera level, a little and more
  // above): no visible face washed out, its highlight included.
  for (const double pitch : {0.0, 15.0, 30.0}) {
    double brightest = 0.0;
    double drawnBrightest = 0.0;
    for (int yaw = 0; yaw < 360; yaw += 2) {
      for (const std::array<double, 3> face : {std::array<double, 3>{1, 0, 0}, std::array<double, 3>{-1, 0, 0},
                                               std::array<double, 3>{0, 0, 1}, std::array<double, 3>{0, 0, -1},
                                               std::array<double, 3>{0, 1, 0}}) {
        const std::array<double, 3> normal = turned(face, yaw, pitch);
        if (normal[2] <= 0.05) {
          continue;
        }
        brightest = std::max(brightest, maxChannel(lightReaching(defaults, normal)));
        drawnBrightest = std::max(drawnBrightest, drawn(defaults, normal, 0.0));
      }
    }
    CHECK(brightest <= 0.951);
    CHECK(drawnBrightest < 0.8);
  }

  // Each control changes the light on a face.
  const std::array<double, 3> mainFacing = lightSource(-45, 30);
  const double withMain = gray(lightReaching(defaults, mainFacing));
  ViewLighting changed = defaults;
  changed.light(ViewLightRole::Main).on = false;
  CHECK(gray(lightReaching(changed, mainFacing)) < withMain - 0.5);
  changed = defaults;
  changed.light(ViewLightRole::Main).intensity = 0;
  CHECK(gray(lightReaching(changed, mainFacing)) < withMain - 0.5);
  changed = defaults;
  changed.light(ViewLightRole::Main).horizontal = 45;
  CHECK(gray(lightReaching(changed, mainFacing)) < withMain - 0.1);
  changed = defaults;
  changed.light(ViewLightRole::Main).vertical = -30;
  CHECK(gray(lightReaching(changed, mainFacing)) < withMain - 0.1);
  changed = defaults;
  changed.light(ViewLightRole::Main).color = QColor(Qt::red);
  {
    const LinearRgb tinted = lightReaching(changed, mainFacing);
    CHECK(tinted.red > tinted.green + 0.5 && approx(tinted.green, tinted.blue));
  }
  const std::array<double, 3> backFacing = lightSource(165, 40);
  const std::array<double, 3> fillFacing = lightSource(60, -10);
  changed = defaults;
  changed.light(ViewLightRole::Back).on = false;
  CHECK(gray(lightReaching(changed, backFacing)) < gray(lightReaching(defaults, backFacing)) - 0.2);
  changed = defaults;
  changed.light(ViewLightRole::Fill).intensity = 80;
  CHECK(gray(lightReaching(changed, fillFacing)) > gray(lightReaching(defaults, fillFacing)) + 0.4);
  changed = defaults;
  changed.ambientIntensity = 0;
  CHECK(approx(gray(lightReaching(defaults, front)) - gray(lightReaching(changed, front)), 0.30));
  changed = defaults;
  changed.ambientColor = QColor(Qt::blue);
  {
    const LinearRgb ambientOnly = lightReaching(changed, lightSource(0, -89));
    CHECK(ambientOnly.blue > ambientOnly.red);
  }
  // Brightness in Dark's share scales every light alike.
  CHECK(approx(gray(lightReaching(defaults, top, 0.75)), topLight * 0.75));
  // A highlight only where a light falls.
  CHECK(gray(highlightReaching(defaults, lightSource(-22, 15), 32.0)) > 0.3);
  CHECK(approx(gray(highlightReaching(defaults, lightSource(0, -89), 32.0)), 0.0, 1e-3));

  // The settings: nothing saved (older settings) reads as the defaults.
  CHECK(savedViewLighting() == defaults);
  CHECK(!saveViewLighting(defaults));
  CHECK(told == 0);
  const QStringList keys = lightingSettingsKeys();
  CHECK(keys.size() == 19);
  for (const QString& key : keys) {
    CHECK(key.startsWith(QStringLiteral("view/lights/")));
  }
  CHECK(keys.contains(QStringLiteral("view/lights/main/horizontal")));
  CHECK(keys.contains(QStringLiteral("view/lights/ambient/intensity")));
  // A change saved, read back as the next start reads it, told once.
  ViewLighting chosen = defaults;
  chosen.light(ViewLightRole::Main).horizontal = 100;
  chosen.light(ViewLightRole::Main).vertical = -46;
  chosen.light(ViewLightRole::Main).intensity = 90;
  chosen.light(ViewLightRole::Back).on = false;
  chosen.light(ViewLightRole::Fill).color = QColor(0xe0, 0xf0, 0xff);
  chosen.ambientColor = QColor(0xff, 0xf8, 0xf0);
  chosen.ambientIntensity = 20;
  chosen.groundShadows = true; // off by default, each by itself (mitcad#8209)
  CHECK(chosen != defaults && !defaults.groundShadows && !defaults.ambientOcclusion);
  CHECK(saveViewLighting(chosen));
  CHECK(told == 1);
  CHECK(savedViewLighting() == chosen);
  CHECK(QSettings().value(QStringLiteral("view/lights/main/horizontal")).toInt() == 100);
  CHECK(QSettings().value(QStringLiteral("view/lights/fill/color")).toString() == QStringLiteral("#e0f0ff"));
  CHECK(!QSettings().value(QStringLiteral("view/lights/back/on")).toBool());
  CHECK(!saveViewLighting(chosen)); // no change
  CHECK(told == 1);
  // Values out of their range bounded; values of no kind the defaults.
  QSettings().setValue(QStringLiteral("view/lights/main/horizontal"), 400);
  QSettings().setValue(QStringLiteral("view/lights/main/vertical"), -120);
  QSettings().setValue(QStringLiteral("view/lights/fill/intensity"), 150);
  QSettings().setValue(QStringLiteral("view/lights/ambient/color"), QStringLiteral("not a color"));
  QSettings().setValue(QStringLiteral("view/lights/back/on"), QStringLiteral("maybe"));
  QSettings().setValue(QStringLiteral("view/lights/fill/vertical"), QStringLiteral("high"));
  {
    const ViewLighting read = savedViewLighting();
    CHECK(read.light(ViewLightRole::Main).horizontal == 180);
    CHECK(read.light(ViewLightRole::Main).vertical == -90);
    CHECK(read.light(ViewLightRole::Fill).intensity == 100);
    CHECK(read.ambientColor.rgb() == defaults.ambientColor.rgb());
    CHECK(read.light(ViewLightRole::Back).on == defaults.light(ViewLightRole::Back).on);
    CHECK(read.light(ViewLightRole::Fill).vertical == defaults.light(ViewLightRole::Fill).vertical);
  }
  // A light saved see-through is kept opaque, a value out of range bounded.
  ViewLighting outside = chosen;
  outside.light(ViewLightRole::Main).color = QColor(0x40, 0x40, 0x40, 0x80);
  outside.light(ViewLightRole::Main).intensity = 300;
  CHECK(saveViewLighting(outside));
  CHECK(savedViewLighting().light(ViewLightRole::Main).color.alpha() == 255);
  CHECK(savedViewLighting().light(ViewLightRole::Main).intensity == 100);
  // Restore Defaults: the defaults saved again, the windows told.
  told = 0;
  CHECK(saveViewLighting(ViewLighting::defaults()));
  CHECK(savedViewLighting().isDefault());
  CHECK(told == 1);

  // The Preview: a sphere at the left, a box at the right.
  LightingPreview preview;
  preview.setBodyColor(QColor(Qt::lightGray));
  preview.setBackground(QColor(Qt::darkGray), QColor(Qt::darkGray));
  preview.setLighting(defaults);
  const QSize size(200, 100);
  const QImage lit = preview.render(size, 1.0);
  CHECK(lit.width() == 200 && lit.height() == 100);
  // Where the Main light falls on the sphere (centre 60, 50, radius 40).
  const QPoint mainSpot(35, 30);
  ViewLighting noMain = defaults;
  noMain.light(ViewLightRole::Main).on = false;
  preview.setLighting(noMain);
  const QImage withoutMain = preview.render(size, 1.0);
  CHECK(brightness(lit.pixel(mainSpot)) > brightness(withoutMain.pixel(mainSpot)) + 60);
  // No light at all: black.
  ViewLighting dark = defaults;
  for (DirectionalViewLight& light : dark.lights) {
    light.on = false;
  }
  dark.ambientIntensity = 0;
  preview.setLighting(dark);
  CHECK(brightness(preview.render(size, 1.0).pixel(QPoint(60, 50))) == 0);
  // Brightness in Dark's share darkens it.
  preview.setLighting(defaults);
  preview.setBrightness(0.6);
  CHECK(brightness(preview.render(size, 1.0).pixel(QPoint(60, 50))) < brightness(lit.pixel(QPoint(60, 50))));
  preview.setBrightness(1.0);
  // The box's three faces apart (centre 144, 50).
  const int boxTop = brightness(lit.pixel(QPoint(144, 31)));
  const int boxRight = brightness(lit.pixel(QPoint(160, 69)));
  const int boxLeft = brightness(lit.pixel(QPoint(128, 69)));
  CHECK(boxTop > boxLeft + 30);
  CHECK(boxLeft > boxRight + 30);
  // A device pixel ratio of 2: twice the pixels.
  const QImage sharp = preview.render(size, 2.0);
  CHECK(sharp.width() == 400 && sharp.height() == 200);

  // The most light a face the camera sees takes (brightestLight,
  // mitcad#5422: the selection's lit fill reflects its color divided by
  // it). The balanced lights: the face turned to the Main light, the
  // Ambient light's 30 % and the Main light's 65 % (the others fall on it
  // from behind), and no sampled face more; at Brightness in Dark's share
  // the same share of it.
  CHECK(approx(brightestLight(defaults), 0.95, 1e-3));
  CHECK(approx(brightestLight(defaults, 0.6), 0.57, 1e-3));
  const std::array<double, 3> toMain =
      lightSource(defaults.light(ViewLightRole::Main).horizontal, defaults.light(ViewLightRole::Main).vertical);
  CHECK(approx(maxChannel(lightReaching(defaults, toMain)), 0.95, 1e-6));
  // Every light at full strength: over 1, and the fill's reflectance
  // 1 / it keeps every face the camera sees at most at the fill's color
  // (no washout to white where the light falls head-on, mitcad#149).
  ViewLighting strong = defaults;
  for (DirectionalViewLight& light : strong.lights) {
    light.intensity = 100;
  }
  strong.ambientIntensity = 100;
  const double strongest = brightestLight(strong);
  CHECK(strongest > 2.0);
  double reflected = 0.0;
  for (int yaw = -85; yaw <= 85; yaw += 5) {
    for (int pitch = -85; pitch <= 85; pitch += 5) {
      const LinearRgb light = lightReaching(strong, turned({0.0, 0.0, 1.0}, yaw, pitch));
      reflected = std::max(reflected, maxChannel(light) / strongest);
    }
  }
  CHECK(reflected <= 1.0 + 1e-6);
  CHECK(reflected > 0.99);
  // A light from behind the faces reaches none of them: the ambient light
  // only. No light at all: 0.
  ViewLighting fromBehind = defaults;
  fromBehind.light(ViewLightRole::Main).horizontal = 180;
  fromBehind.light(ViewLightRole::Main).vertical = 0;
  fromBehind.light(ViewLightRole::Back).on = false;
  fromBehind.light(ViewLightRole::Fill).on = false;
  CHECK(approx(brightestLight(fromBehind), 0.3, 1e-6));
  CHECK(approx(brightestLight(dark), 0.0, 1e-12));

  QObject::disconnect(counting);
  QSettings().remove(QStringLiteral("view/lights"));
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(viewLightingTests);
