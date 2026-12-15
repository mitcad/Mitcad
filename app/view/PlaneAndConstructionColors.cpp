// SPDX-License-Identifier: MIT
#include "view/PlaneAndConstructionColors.hpp"

#include <algorithm>

#include <QSettings>
#include <QString>

#include "framework/Theme.hpp"

namespace mitcad {
namespace {

constexpr const char* kPlaneKey = "view/planeColor";
constexpr const char* kConstructionKey = "sketch/constructionColor";

// The choices as read or last saved (savedPlaneColor,
// savedConstructionCurveColor); the outer optional is "not read yet".
std::optional<std::optional<QColor>>& cachedPlane() {
  static std::optional<std::optional<QColor>> plane;
  return plane;
}

std::optional<std::optional<QColor>>& cachedConstruction() {
  static std::optional<std::optional<QColor>> construction;
  return construction;
}

// A colour of the user's own, opaque; nothing for none or the default.
std::optional<QColor> ownColor(const std::optional<QColor>& color, const QColor& fallback) {
  if (!color || !color->isValid()) {
    return std::nullopt;
  }
  const QColor opaque(color->rgb());
  if (opaque.rgb() == fallback.rgb()) {
    return std::nullopt;
  }
  return opaque;
}

std::optional<QColor> loadColor(const QSettings& settings, const char* key, const QColor& fallback) {
  const QString text = settings.value(QLatin1String(key)).toString();
  if (text.isEmpty()) {
    return std::nullopt;
  }
  return ownColor(QColor(text), fallback);
}

void storeColor(QSettings& settings, const char* key, const std::optional<QColor>& color, const QColor& fallback) {
  const std::optional<QColor> own = ownColor(color, fallback);
  if (own) {
    settings.setValue(QLatin1String(key), own->name());
  } else {
    settings.remove(QLatin1String(key));
  }
}

bool sameChoice(const std::optional<QColor>& a, const std::optional<QColor>& b) {
  return a.has_value() == b.has_value() && (!a || a->rgb() == b->rgb());
}

} // namespace

QColor defaultPlaneColor() { return viewColor(ColorRole::DatumPlane, false); }

std::optional<QColor> loadPlaneColor(const QSettings& settings) {
  return loadColor(settings, kPlaneKey, defaultPlaneColor());
}

void storePlaneColor(QSettings& settings, const std::optional<QColor>& color) {
  storeColor(settings, kPlaneKey, color, defaultPlaneColor());
}

std::optional<QColor> savedPlaneColor() {
  std::optional<std::optional<QColor>>& cached = cachedPlane();
  if (!cached) {
    cached = loadPlaneColor(QSettings());
  }
  return *cached;
}

bool savePlaneColor(const std::optional<QColor>& color) {
  const std::optional<QColor> own = ownColor(color, defaultPlaneColor());
  if (sameChoice(savedPlaneColor(), own)) {
    return false;
  }
  {
    QSettings settings;
    storePlaneColor(settings, own);
  }
  cachedPlane() = own;
  emit PlaneAndConstructionColorsNotifier::instance().changed();
  return true;
}

QColor shownPlaneColor() { return savedPlaneColor().value_or(defaultPlaneColor()); }

QColor planeOutlineColor(const QColor& fill) {
  const QColor hsl = QColor(fill.rgb()).toHsl();
  const double lightness = std::clamp(hsl.lightnessF() - 0.2, 0.45, 0.58);
  return QColor::fromHslF(hsl.hslHueF(), hsl.hslSaturationF(), static_cast<float>(lightness)).toRgb();
}

QColor defaultConstructionCurveColor() { return viewColor(ColorRole::SketchConstruction, false); }

std::optional<QColor> loadConstructionCurveColor(const QSettings& settings) {
  return loadColor(settings, kConstructionKey, defaultConstructionCurveColor());
}

void storeConstructionCurveColor(QSettings& settings, const std::optional<QColor>& color) {
  storeColor(settings, kConstructionKey, color, defaultConstructionCurveColor());
}

std::optional<QColor> savedConstructionCurveColor() {
  std::optional<std::optional<QColor>>& cached = cachedConstruction();
  if (!cached) {
    cached = loadConstructionCurveColor(QSettings());
  }
  return *cached;
}

bool saveConstructionCurveColor(const std::optional<QColor>& color) {
  const std::optional<QColor> own = ownColor(color, defaultConstructionCurveColor());
  if (sameChoice(savedConstructionCurveColor(), own)) {
    return false;
  }
  {
    QSettings settings;
    storeConstructionCurveColor(settings, own);
  }
  cachedConstruction() = own;
  emit PlaneAndConstructionColorsNotifier::instance().changed();
  return true;
}

QColor constructionCurveColor() { return savedConstructionCurveColor().value_or(defaultConstructionCurveColor()); }

QString describeChosenColor(const std::optional<QColor>& color) {
  return color ? color->name() : QStringLiteral("default");
}

PlaneAndConstructionColorsNotifier& PlaneAndConstructionColorsNotifier::instance() {
  static PlaneAndConstructionColorsNotifier notifier;
  return notifier;
}

} // namespace mitcad
