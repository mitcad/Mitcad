// SPDX-License-Identifier: MIT
#include "ScreenScale.hpp"

#include <cmath>

#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QStringList>

#include "../drawings/DrawingTools.hpp"

namespace mitcad {

namespace {

bool keptDensity(double density) {
  return std::isfinite(density) && density >= kLeastPixelsPerMm && density <= kMostPixelsPerMm;
}

} // namespace

QString screenCalibrationsKey() { return QStringLiteral("view/screenCalibrations"); }

QString screenKey(const QString& name, const QRect& geometry) {
  const QString place = QStringLiteral("%1,%2 %3x%4")
                            .arg(geometry.x())
                            .arg(geometry.y())
                            .arg(geometry.width())
                            .arg(geometry.height());
  const QString trimmed = name.trimmed();
  return trimmed.isEmpty() ? place : QStringLiteral("%1 at %2").arg(trimmed, place);
}

std::optional<double> ScreenCalibrations::of(const QString& screen) const {
  const auto found = pixelsPerMm.constFind(screen);
  if (found == pixelsPerMm.constEnd() || !keptDensity(found.value())) {
    return std::nullopt;
  }
  return found.value();
}

void ScreenCalibrations::set(const QString& screen, double density) {
  if (screen.isEmpty() || !keptDensity(density)) {
    return;
  }
  pixelsPerMm.insert(screen, density);
}

void ScreenCalibrations::clear(const QString& screen) { pixelsPerMm.remove(screen); }

ScreenCalibrations ScreenCalibrations::load(const QSettings& settings) {
  ScreenCalibrations out;
  const QJsonObject kept =
      QJsonDocument::fromJson(settings.value(screenCalibrationsKey()).toString().toUtf8()).object();
  for (auto it = kept.constBegin(); it != kept.constEnd(); ++it) {
    if (it.value().isDouble()) {
      out.set(it.key(), it.value().toDouble());
    }
  }
  return out;
}

void ScreenCalibrations::save(QSettings& settings) const {
  if (pixelsPerMm.isEmpty()) {
    settings.remove(screenCalibrationsKey());
    return;
  }
  QJsonObject kept;
  for (auto it = pixelsPerMm.constBegin(); it != pixelsPerMm.constEnd(); ++it) {
    kept.insert(it.key(), it.value());
  }
  settings.setValue(screenCalibrationsKey(), QString::fromUtf8(QJsonDocument(kept).toJson(QJsonDocument::Compact)));
}

QString ScreenCalibrations::describe() const {
  if (pixelsPerMm.isEmpty()) {
    return QStringLiteral("none");
  }
  QStringList parts;
  for (auto it = pixelsPerMm.constBegin(); it != pixelsPerMm.constEnd(); ++it) {
    parts << QStringLiteral("%1 %2 px/mm").arg(it.key()).arg(it.value(), 0, 'f', 4);
  }
  return parts.join(QStringLiteral("; "));
}

ScreenCalibrations savedScreenCalibrations() { return ScreenCalibrations::load(QSettings()); }

bool saveScreenCalibrations(const ScreenCalibrations& calibrations) {
  ScreenCalibrations cleaned;
  for (auto it = calibrations.pixelsPerMm.constBegin(); it != calibrations.pixelsPerMm.constEnd(); ++it) {
    cleaned.set(it.key(), it.value());
  }
  if (savedScreenCalibrations() == cleaned) {
    return false;
  }
  QSettings settings;
  cleaned.save(settings);
  return true;
}

double systemPixelsPerMm(double physicalDotsPerInch, double devicePixelRatio) {
  const double ratio = std::isfinite(devicePixelRatio) && devicePixelRatio > 0.0 ? devicePixelRatio : 1.0;
  const double density = physicalDotsPerInch * ratio / 25.4;
  return keptDensity(density) ? density : kNominalDotsPerInch * ratio / 25.4;
}

std::optional<double> calibratedPixelsPerMm(double drawnPixels, double measuredMm) {
  if (!std::isfinite(measuredMm) || measuredMm < kLeastMeasuredMm || measuredMm > kMostMeasuredMm ||
      !std::isfinite(drawnPixels) || !(drawnPixels > 0.0)) {
    return std::nullopt;
  }
  const double density = drawnPixels / measuredMm;
  if (!keptDensity(density)) {
    return std::nullopt;
  }
  return density;
}

QString ScreenDensity::source() const { return calibrated ? QStringLiteral("calibrated") : QStringLiteral("system"); }

ScreenDensity screenDensity(const ScreenCalibrations& calibrations, const QString& screen, double systemDensity) {
  if (const std::optional<double> calibrated = calibrations.of(screen)) {
    return {*calibrated, true};
  }
  return {systemDensity, false};
}

std::optional<ZoomScale> zoomScale(const QString& typed) {
  QString text;
  const std::optional<double> ratio = drawings::scaleRatio(typed.trimmed(), &text);
  if (!ratio) {
    return std::nullopt;
  }
  return ZoomScale{*ratio, text};
}

std::optional<double> scaledViewHeight(double viewPixels, double density, double scale) {
  if (!std::isfinite(viewPixels) || !(viewPixels > 0.0) || !std::isfinite(density) || !(density > 0.0) ||
      !std::isfinite(scale) || !(scale > 0.0)) {
    return std::nullopt;
  }
  const double height = viewPixels / density / scale;
  if (!std::isfinite(height) || !(height > 0.0)) {
    return std::nullopt;
  }
  return height;
}

} // namespace mitcad
