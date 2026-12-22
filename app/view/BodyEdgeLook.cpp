// SPDX-License-Identifier: MIT
#include "view/BodyEdgeLook.hpp"

#include <initializer_list>

#include <QSettings>
#include <QVariant>

#include "framework/Theme.hpp"

namespace mitcad {
namespace {

constexpr const char* kColorKey = "view/bodyEdgeColor";
constexpr const char* kWidthKey = "view/bodyEdgeWidth";
constexpr const char* kIgnoreAppearancesKey = "view/bodyEdgeIgnoreAppearances"; // mitcad#5819

} // namespace

QColor defaultBodyEdgeColor() { return viewColor(ColorRole::Edge, false); }

QString bodyEdgeWidthId(BodyEdgeWidth width) {
  switch (width) {
  case BodyEdgeWidth::Thin:
    break;
  case BodyEdgeWidth::Medium:
    return QStringLiteral("medium");
  case BodyEdgeWidth::Thick:
    return QStringLiteral("thick");
  }
  return QStringLiteral("thin");
}

std::optional<BodyEdgeWidth> bodyEdgeWidthFromId(const QString& id) {
  for (const BodyEdgeWidth width : {BodyEdgeWidth::Thin, BodyEdgeWidth::Medium, BodyEdgeWidth::Thick}) {
    if (id == bodyEdgeWidthId(width)) {
      return width;
    }
  }
  return std::nullopt;
}

double bodyEdgeDevicePixels(BodyEdgeWidth width, double deviceRatio) {
  const double ratio = deviceRatio > 0.0 ? deviceRatio : 1.0;
  switch (width) {
  case BodyEdgeWidth::Thin:
    break;
  case BodyEdgeWidth::Medium:
    return 1.5 * ratio;
  case BodyEdgeWidth::Thick:
    return 2.0 * ratio;
  }
  return 1.0;
}

BodyEdgeLook BodyEdgeLook::load(const QSettings& settings) {
  BodyEdgeLook look;
  const QColor color(settings.value(QLatin1String(kColorKey)).toString());
  if (color.isValid()) {
    look.color = QColor(color.rgb()); // opaque
  }
  look.width =
      bodyEdgeWidthFromId(settings.value(QLatin1String(kWidthKey)).toString()).value_or(BodyEdgeWidth::Thin);
  look.ignoreAppearances = settings.value(QLatin1String(kIgnoreAppearancesKey), false).toBool();
  return look;
}

void BodyEdgeLook::save(QSettings& settings) const {
  settings.setValue(QLatin1String(kColorKey), QColor(color.rgb()).name());
  settings.setValue(QLatin1String(kWidthKey), bodyEdgeWidthId(width));
  settings.setValue(QLatin1String(kIgnoreAppearancesKey), ignoreAppearances);
}

QString BodyEdgeLook::describe() const {
  return QStringLiteral("color %1, width %2%3")
      .arg(color.name(), bodyEdgeWidthId(width),
           ignoreAppearances ? QStringLiteral(", appearances ignored in wireframe") : QString());
}

BodyEdgeLook savedBodyEdgeLook() { return BodyEdgeLook::load(QSettings()); }

bool saveBodyEdgeLook(const BodyEdgeLook& look) {
  BodyEdgeLook opaque = look;
  opaque.color = look.color.isValid() ? QColor(look.color.rgb()) : defaultBodyEdgeColor();
  if (savedBodyEdgeLook() == opaque) {
    return false;
  }
  {
    QSettings settings;
    opaque.save(settings);
  }
  emit BodyEdgeLookNotifier::instance().changed();
  return true;
}

BodyEdgeLookNotifier& BodyEdgeLookNotifier::instance() {
  static BodyEdgeLookNotifier notifier;
  return notifier;
}

} // namespace mitcad
