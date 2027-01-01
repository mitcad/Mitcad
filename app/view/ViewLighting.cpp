// SPDX-License-Identifier: MIT
#include "view/ViewLighting.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kPrefix = "view/lights/";
constexpr const char* kGroundShadowsKey = "view/lights/groundShadows";
constexpr const char* kAmbientOcclusionKey = "view/lights/ambientOcclusion";
constexpr double kPi = 3.14159265358979323846;

QString key(const QString& light, const char* field) {
  return QLatin1String(kPrefix) + light + QLatin1Char('/') + QLatin1String(field);
}

int readInt(const QSettings& settings, const QString& name, int fallback, int low, int high) {
  bool number = false;
  const int value = settings.value(name).toInt(&number);
  return number ? std::clamp(value, low, high) : fallback;
}

QColor readColor(const QSettings& settings, const QString& name, const QColor& fallback) {
  const QColor color(settings.value(name).toString());
  return color.isValid() ? QColor(color.rgb()) : fallback;
}

bool readBool(const QSettings& settings, const QString& name, bool fallback) {
  const QVariant value = settings.value(name);
  if (!value.isValid()) {
    return fallback;
  }
  const QString text = value.toString().trimmed().toLower();
  if (text == QLatin1String("true") || text == QLatin1String("1")) {
    return true;
  }
  if (text == QLatin1String("false") || text == QLatin1String("0")) {
    return false;
  }
  return fallback;
}

double dot(const std::array<double, 3>& a, const std::array<double, 3>& b) {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

constexpr ViewLightRole kRoles[kViewLightCount] = {ViewLightRole::Main, ViewLightRole::Back, ViewLightRole::Fill};

} // namespace

ViewLighting ViewLighting::defaults() {
  ViewLighting lighting;
  DirectionalViewLight& main = lighting.light(ViewLightRole::Main);
  main.horizontal = -45;
  main.vertical = 30;
  main.intensity = 65;
  DirectionalViewLight& back = lighting.light(ViewLightRole::Back);
  back.horizontal = 165;
  back.vertical = 40;
  back.intensity = 30;
  DirectionalViewLight& fill = lighting.light(ViewLightRole::Fill);
  fill.horizontal = 60;
  fill.vertical = -10;
  fill.intensity = 25;
  lighting.ambientIntensity = 30;
  return lighting;
}

ViewLighting ViewLighting::bounded() const {
  ViewLighting result = *this;
  for (DirectionalViewLight& light : result.lights) {
    light.horizontal = std::clamp(light.horizontal, kMinLightHorizontal, kMaxLightHorizontal);
    light.vertical = std::clamp(light.vertical, kMinLightVertical, kMaxLightVertical);
    light.intensity = std::clamp(light.intensity, kMinLightIntensity, kMaxLightIntensity);
    light.color = light.color.isValid() ? QColor(light.color.rgb()) : QColor(Qt::white);
  }
  result.ambientIntensity = std::clamp(result.ambientIntensity, kMinLightIntensity, kMaxLightIntensity);
  result.ambientColor = result.ambientColor.isValid() ? QColor(result.ambientColor.rgb()) : QColor(Qt::white);
  return result;
}

ViewLighting ViewLighting::load(const QSettings& settings) {
  const ViewLighting fallback = defaults();
  ViewLighting lighting = fallback;
  for (const ViewLightRole role : kRoles) {
    const QString id = viewLightId(role);
    const DirectionalViewLight& was = fallback.light(role);
    DirectionalViewLight& light = lighting.light(role);
    light.on = readBool(settings, key(id, "on"), was.on);
    light.horizontal =
        readInt(settings, key(id, "horizontal"), was.horizontal, kMinLightHorizontal, kMaxLightHorizontal);
    light.vertical = readInt(settings, key(id, "vertical"), was.vertical, kMinLightVertical, kMaxLightVertical);
    light.color = readColor(settings, key(id, "color"), was.color);
    light.intensity = readInt(settings, key(id, "intensity"), was.intensity, kMinLightIntensity, kMaxLightIntensity);
  }
  const QString ambient = QStringLiteral("ambient");
  lighting.ambientColor = readColor(settings, key(ambient, "color"), fallback.ambientColor);
  lighting.ambientIntensity = readInt(settings, key(ambient, "intensity"), fallback.ambientIntensity,
                                      kMinLightIntensity, kMaxLightIntensity);
  lighting.groundShadows = readBool(settings, QLatin1String(kGroundShadowsKey), fallback.groundShadows);
  lighting.ambientOcclusion = readBool(settings, QLatin1String(kAmbientOcclusionKey), fallback.ambientOcclusion);
  return lighting;
}

void ViewLighting::save(QSettings& settings) const {
  const ViewLighting kept = bounded();
  for (const ViewLightRole role : kRoles) {
    const QString id = viewLightId(role);
    const DirectionalViewLight& light = kept.light(role);
    settings.setValue(key(id, "on"), light.on);
    settings.setValue(key(id, "horizontal"), light.horizontal);
    settings.setValue(key(id, "vertical"), light.vertical);
    settings.setValue(key(id, "color"), light.color.name());
    settings.setValue(key(id, "intensity"), light.intensity);
  }
  const QString ambient = QStringLiteral("ambient");
  settings.setValue(key(ambient, "color"), kept.ambientColor.name());
  settings.setValue(key(ambient, "intensity"), kept.ambientIntensity);
  settings.setValue(QLatin1String(kGroundShadowsKey), kept.groundShadows);
  settings.setValue(QLatin1String(kAmbientOcclusionKey), kept.ambientOcclusion);
}

QString ViewLighting::describe() const {
  QStringList parts;
  for (const ViewLightRole role : kRoles) {
    const DirectionalViewLight& shown = light(role);
    parts << QStringLiteral("%1 %2 %3° %4° %5 %6%")
                 .arg(viewLightId(role), shown.on ? QStringLiteral("on") : QStringLiteral("off"))
                 .arg(shown.horizontal)
                 .arg(shown.vertical)
                 .arg(shown.color.name())
                 .arg(shown.intensity);
  }
  parts << QStringLiteral("ambient %1 %2%").arg(ambientColor.name()).arg(ambientIntensity);
  if (groundShadows) {
    parts << QStringLiteral("ground shadows on");
  }
  if (ambientOcclusion) {
    parts << QStringLiteral("ambient occlusion on");
  }
  return parts.join(QStringLiteral(", "));
}

QString viewLightId(ViewLightRole role) {
  switch (role) {
  case ViewLightRole::Main:
    return QStringLiteral("main");
  case ViewLightRole::Back:
    return QStringLiteral("back");
  case ViewLightRole::Fill:
    return QStringLiteral("fill");
  }
  return QStringLiteral("main");
}

QStringList lightingSettingsKeys() {
  QStringList keys;
  for (const ViewLightRole role : kRoles) {
    const QString id = viewLightId(role);
    for (const char* field : {"on", "horizontal", "vertical", "color", "intensity"}) {
      keys << key(id, field);
    }
  }
  keys << key(QStringLiteral("ambient"), "color") << key(QStringLiteral("ambient"), "intensity");
  keys << QLatin1String(kGroundShadowsKey) << QLatin1String(kAmbientOcclusionKey);
  return keys;
}

double linearFromSrgb(double channel) {
  const double c = std::clamp(channel, 0.0, 1.0);
  return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
}

double srgbFromLinear(double channel) {
  const double c = std::clamp(channel, 0.0, 1.0);
  return c <= 0.0031308 ? c * 12.92 : 1.055 * std::pow(c, 1.0 / 2.4) - 0.055;
}

LinearRgb lightColor(const QColor& color, int percent, double scale) {
  const double share = std::clamp(percent, kMinLightIntensity, kMaxLightIntensity) / 100.0 * std::max(0.0, scale);
  const QColor shown = color.isValid() ? color : QColor(Qt::white);
  return {linearFromSrgb(shown.redF()) * share, linearFromSrgb(shown.greenF()) * share,
          linearFromSrgb(shown.blueF()) * share};
}

std::array<double, 3> lightSource(int horizontal, int vertical) {
  const double h = horizontal * kPi / 180.0;
  const double v = vertical * kPi / 180.0;
  return {std::cos(v) * std::sin(h), std::sin(v), std::cos(v) * std::cos(h)};
}

LinearRgb lightReaching(const ViewLighting& lighting, const std::array<double, 3>& normal, double scale) {
  LinearRgb sum = lightColor(lighting.ambientColor, lighting.ambientIntensity, scale);
  for (const DirectionalViewLight& light : lighting.lights) {
    if (!light.on) {
      continue;
    }
    const double facing = std::max(0.0, dot(normal, lightSource(light.horizontal, light.vertical)));
    const LinearRgb color = lightColor(light.color, light.intensity, scale);
    sum.red += color.red * facing;
    sum.green += color.green * facing;
    sum.blue += color.blue * facing;
  }
  return sum;
}

LinearRgb highlightReaching(const ViewLighting& lighting, const std::array<double, 3>& normal, double shininess,
                            double scale) {
  LinearRgb sum;
  for (const DirectionalViewLight& light : lighting.lights) {
    if (!light.on) {
      continue;
    }
    const std::array<double, 3> source = lightSource(light.horizontal, light.vertical);
    if (dot(normal, source) <= 0.0) {
      continue; // the face turns away from the light: no highlight
    }
    // Half-way between the light and the viewer (0, 0, 1).
    std::array<double, 3> half = {source[0], source[1], source[2] + 1.0};
    const double length = std::sqrt(dot(half, half));
    if (length <= 1e-9) {
      continue;
    }
    for (double& c : half) {
      c /= length;
    }
    const double shine = std::pow(std::max(0.0, dot(normal, half)), shininess);
    const LinearRgb color = lightColor(light.color, light.intensity, scale);
    sum.red += color.red * shine;
    sum.green += color.green * shine;
    sum.blue += color.blue * shine;
  }
  return sum;
}

double brightestLight(const ViewLighting& lighting, double scale) {
  // As lightReaching sums them, the lights' directions and colors found
  // once: every degree from the viewer's direction (tilt 0) to side-on
  // (90), all round, comes within a few parts in a hundred thousand of the
  // true peak.
  const LinearRgb ambient = lightColor(lighting.ambientColor, lighting.ambientIntensity, scale);
  std::array<std::array<double, 3>, kViewLightCount> sources{};
  std::array<LinearRgb, kViewLightCount> colors{};
  for (int i = 0; i < kViewLightCount; ++i) {
    const DirectionalViewLight& light = lighting.lights[static_cast<std::size_t>(i)];
    sources[static_cast<std::size_t>(i)] = lightSource(light.horizontal, light.vertical);
    colors[static_cast<std::size_t>(i)] = light.on ? lightColor(light.color, light.intensity, scale) : LinearRgb{};
  }
  double brightest = 0.0;
  for (int tilt = 0; tilt <= 90; ++tilt) {
    const double t = tilt * kPi / 180.0;
    const int turns = tilt == 0 ? 1 : 360;
    for (int turn = 0; turn < turns; ++turn) {
      const double r = turn * kPi / 180.0;
      const std::array<double, 3> normal = {std::sin(t) * std::cos(r), std::sin(t) * std::sin(r), std::cos(t)};
      LinearRgb sum = ambient;
      for (std::size_t i = 0; i < sources.size(); ++i) {
        const double facing = std::max(0.0, dot(normal, sources[i]));
        sum.red += colors[i].red * facing;
        sum.green += colors[i].green * facing;
        sum.blue += colors[i].blue * facing;
      }
      brightest = std::max({brightest, sum.red, sum.green, sum.blue});
    }
  }
  return brightest;
}

ViewLighting savedViewLighting() { return ViewLighting::load(QSettings()); }

bool saveViewLighting(const ViewLighting& lighting) {
  const ViewLighting kept = lighting.bounded();
  if (savedViewLighting() == kept) {
    return false;
  }
  {
    QSettings settings;
    kept.save(settings);
  }
  emit ViewLightingNotifier::instance().changed();
  return true;
}

ViewLightingNotifier& ViewLightingNotifier::instance() {
  static ViewLightingNotifier notifier;
  return notifier;
}

} // namespace mitcad
