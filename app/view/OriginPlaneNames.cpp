// SPDX-License-Identifier: MIT
#include "view/OriginPlaneNames.hpp"

#include <QSettings>

namespace mitcad {
namespace {

QString keyOf(const QString& uid) { return QStringLiteral("view/originPlaneNames/") + uid; }

} // namespace

const QStringList& originPlaneIds() {
  static const QStringList ids = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")};
  return ids;
}

bool isOriginPlaneId(const QString& uid) { return originPlaneIds().contains(uid); }

QString OriginPlaneNames::of(const QString& uid) const {
  if (uid == QLatin1String("xy")) {
    return xy;
  }
  if (uid == QLatin1String("xz")) {
    return xz;
  }
  if (uid == QLatin1String("yz")) {
    return yz;
  }
  return QString();
}

void OriginPlaneNames::set(const QString& uid, const QString& name) {
  const QString cleaned = clean(name);
  if (uid == QLatin1String("xy")) {
    xy = cleaned;
  } else if (uid == QLatin1String("xz")) {
    xz = cleaned;
  } else if (uid == QLatin1String("yz")) {
    yz = cleaned;
  }
}

QString OriginPlaneNames::clean(const QString& name) {
  QString text = name;
  for (QChar& c : text) {
    if (c == QLatin1Char('\n') || c == QLatin1Char('\r') || c == QLatin1Char('\t')) {
      c = QLatin1Char(' ');
    }
  }
  text = text.trimmed();
  if (text.size() > kOriginPlaneNameMaxLength) {
    text = text.left(kOriginPlaneNameMaxLength).trimmed();
  }
  return text;
}

OriginPlaneNames OriginPlaneNames::load(const QSettings& settings) {
  OriginPlaneNames names;
  for (const QString& uid : originPlaneIds()) {
    names.set(uid, settings.value(keyOf(uid)).toString());
  }
  return names;
}

void OriginPlaneNames::save(QSettings& settings) const {
  for (const QString& uid : originPlaneIds()) {
    const QString name = of(uid);
    if (name.isEmpty()) {
      settings.remove(keyOf(uid));
    } else {
      settings.setValue(keyOf(uid), name);
    }
  }
}

QString OriginPlaneNames::describe() const {
  QStringList parts;
  for (const QString& uid : originPlaneIds()) {
    const QString name = of(uid);
    parts << QStringLiteral("%1 %2").arg(uid.toUpper(), name.isEmpty() ? QStringLiteral("built-in") : name);
  }
  return parts.join(QStringLiteral(", "));
}

OriginPlaneNames savedOriginPlaneNames() { return OriginPlaneNames::load(QSettings()); }

bool saveOriginPlaneNames(const OriginPlaneNames& names) {
  OriginPlaneNames cleaned;
  for (const QString& uid : originPlaneIds()) {
    cleaned.set(uid, names.of(uid));
  }
  if (savedOriginPlaneNames() == cleaned) {
    return false;
  }
  {
    QSettings settings;
    cleaned.save(settings);
  }
  emit OriginPlaneNamesNotifier::instance().changed();
  return true;
}

QString originPlaneLabel(const QString& uid, const QString& builtIn) {
  if (!isOriginPlaneId(uid)) {
    return builtIn;
  }
  const QString name = savedOriginPlaneNames().of(uid);
  return name.isEmpty() ? builtIn : name;
}

OriginPlaneNamesNotifier& OriginPlaneNamesNotifier::instance() {
  static OriginPlaneNamesNotifier notifier;
  return notifier;
}

} // namespace mitcad
