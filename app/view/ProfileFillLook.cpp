// SPDX-License-Identifier: MIT
#include "view/ProfileFillLook.hpp"

#include <algorithm>

#include <QSettings>
#include <QVariant>

#include "framework/Theme.hpp"

namespace mitcad {
namespace {

constexpr const char* kColorKey = "sketch/profileFillColor";
constexpr const char* kOpacityKey = "sketch/profileFillOpacity";

// The application's choice as read or last saved (savedProfileFillLook).
std::optional<ProfileFillLook>& cachedLook() {
  static std::optional<ProfileFillLook> look;
  return look;
}

int clampedOpacity(int percent) { return std::clamp(percent, kMinProfileFillOpacity, kMaxProfileFillOpacity); }

} // namespace

QColor defaultProfileFillColor() { return viewColor(ColorRole::ProfileFill, false); }

QColor ProfileFillLook::fill() const { return color ? QColor(color->rgb()) : defaultProfileFillColor(); }

double ProfileFillLook::transparency() const { return 1.0 - clampedOpacity(opacity) / 100.0; }

double ProfileFillLook::paleTransparency(double defaultPale) const {
  // The pale opacity in the same ratio to the fill's as at the default.
  const double paleRatio = (1.0 - defaultPale) / (kDefaultProfileFillOpacity / 100.0);
  return std::clamp(1.0 - paleRatio * (1.0 - transparency()), 0.0, 1.0);
}

float ProfileFillLook::hoverTransparency(float hover) const {
  return std::max(hover, static_cast<float>(transparency()));
}

ProfileFillLook ProfileFillLook::load(const QSettings& settings) {
  ProfileFillLook look;
  const QColor color(settings.value(QLatin1String(kColorKey)).toString());
  if (color.isValid()) {
    look.color = QColor(color.rgb()); // opaque
  }
  bool ok = false;
  const int percent = settings.value(QLatin1String(kOpacityKey), kDefaultProfileFillOpacity).toInt(&ok);
  look.opacity = ok ? clampedOpacity(percent) : kDefaultProfileFillOpacity;
  return look;
}

void ProfileFillLook::save(QSettings& settings) const {
  if (color && color->isValid()) {
    settings.setValue(QLatin1String(kColorKey), QColor(color->rgb()).name());
  } else {
    settings.remove(QLatin1String(kColorKey)); // follows the role
  }
  settings.setValue(QLatin1String(kOpacityKey), clampedOpacity(opacity));
}

QString ProfileFillLook::describe() const {
  return QStringLiteral("color %1%2, opacity %3 %")
      .arg(fill().name(), color ? QString() : QStringLiteral(" (role)"))
      .arg(clampedOpacity(opacity));
}

ProfileFillLook savedProfileFillLook() {
  std::optional<ProfileFillLook>& cached = cachedLook();
  if (!cached) {
    cached = ProfileFillLook::load(QSettings());
  }
  return *cached;
}

bool saveProfileFillLook(const ProfileFillLook& look) {
  ProfileFillLook kept = look;
  kept.opacity = clampedOpacity(look.opacity);
  if (kept.color) {
    kept.color = QColor(kept.color->rgb()); // opaque
  }
  if (savedProfileFillLook() == kept) {
    return false;
  }
  {
    QSettings settings;
    kept.save(settings);
  }
  cachedLook() = kept;
  emit ProfileFillLookNotifier::instance().changed();
  return true;
}

ProfileFillLookNotifier& ProfileFillLookNotifier::instance() {
  static ProfileFillLookNotifier notifier;
  return notifier;
}

} // namespace mitcad
