// SPDX-License-Identifier: MIT
#include "view/ConstrainedCurveLook.hpp"

#include <QSettings>

namespace mitcad {
namespace {

constexpr const char* kCustomKey = "sketch/constrainedCustomStyle";
constexpr const char* kColorKey = "sketch/constrainedColor";
constexpr const char* kWidthKey = "sketch/constrainedLineWidth";

// The application's choice as read or last saved (savedConstrainedCurveLook).
std::optional<ConstrainedCurveLook>& cachedLook() {
  static std::optional<ConstrainedCurveLook> look;
  return look;
}

} // namespace

QColor defaultConstrainedCurveColor() { return QColor(0x20, 0x9a, 0x48); }

QString constrainedLineWidthId(ConstrainedLineWidth width) {
  switch (width) {
  case ConstrainedLineWidth::Thin:
    return QStringLiteral("thin");
  case ConstrainedLineWidth::Thick:
    return QStringLiteral("thick");
  case ConstrainedLineWidth::Normal:
    break;
  }
  return QStringLiteral("normal");
}

std::optional<ConstrainedLineWidth> constrainedLineWidthFromId(const QString& id) {
  for (const ConstrainedLineWidth width :
       {ConstrainedLineWidth::Thin, ConstrainedLineWidth::Normal, ConstrainedLineWidth::Thick}) {
    if (id == constrainedLineWidthId(width)) {
      return width;
    }
  }
  return std::nullopt;
}

double constrainedCurveWidth(ConstrainedLineWidth width) {
  switch (width) {
  case ConstrainedLineWidth::Thin:
    return 2.0;
  case ConstrainedLineWidth::Thick:
    return 4.0;
  case ConstrainedLineWidth::Normal:
    break;
  }
  return 3.0;
}

ConstrainedCurveLook ConstrainedCurveLook::load(const QSettings& settings) {
  ConstrainedCurveLook look;
  look.custom = settings.value(QLatin1String(kCustomKey), false).toBool();
  const QColor color(settings.value(QLatin1String(kColorKey)).toString());
  if (color.isValid()) {
    look.color = QColor(color.rgb()); // opaque
  }
  look.width = constrainedLineWidthFromId(settings.value(QLatin1String(kWidthKey)).toString())
                   .value_or(ConstrainedLineWidth::Normal);
  return look;
}

void ConstrainedCurveLook::save(QSettings& settings) const {
  settings.setValue(QLatin1String(kCustomKey), custom);
  settings.setValue(QLatin1String(kColorKey), color.name());
  settings.setValue(QLatin1String(kWidthKey), constrainedLineWidthId(width));
}

QString ConstrainedCurveLook::describe() const {
  return custom ? QStringLiteral("custom, color %1, line width %2").arg(color.name(), constrainedLineWidthId(width))
                : QStringLiteral("automatic (color %1, line width %2 kept)")
                      .arg(color.name(), constrainedLineWidthId(width));
}

ConstrainedCurveLook savedConstrainedCurveLook() {
  std::optional<ConstrainedCurveLook>& cached = cachedLook();
  if (!cached) {
    cached = ConstrainedCurveLook::load(QSettings());
  }
  return *cached;
}

bool saveConstrainedCurveLook(const ConstrainedCurveLook& look) {
  if (savedConstrainedCurveLook() == look) {
    return false;
  }
  {
    QSettings settings;
    look.save(settings);
  }
  cachedLook() = look;
  emit ConstrainedCurveLookNotifier::instance().changed();
  return true;
}

ConstrainedCurveLookNotifier& ConstrainedCurveLookNotifier::instance() {
  static ConstrainedCurveLookNotifier notifier;
  return notifier;
}

} // namespace mitcad
