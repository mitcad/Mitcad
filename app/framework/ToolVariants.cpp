// SPDX-License-Identifier: MIT
#include "ToolVariants.hpp"

#include <QSettings>
#include <QVariantMap>
#include <QtLogging>

#include <algorithm>

namespace mitcad {

ToolVariants::ToolVariants(QObject* parent) : QObject(parent) {
  const QSettings settings;
  m_remember = settings.value(rememberKey(), false).toBool();
  m_sync = settings.value(syncKey(), false).toBool();
  if (m_remember) {
    const QVariantMap kept = settings.value(chosenKey()).toMap();
    for (auto it = kept.cbegin(); it != kept.cend(); ++it) {
      const QString id = it.value().toString();
      if (!it.key().isEmpty() && !id.isEmpty()) {
        m_chosen.insert(it.key(), id);
      }
    }
  }
}

ToolVariants& ToolVariants::instance() {
  static ToolVariants* store = new ToolVariants; // lives as long as the application
  return *store;
}

QString ToolVariants::rememberKey() { return QStringLiteral("toolVariants/remember"); }
QString ToolVariants::syncKey() { return QStringLiteral("toolVariants/sync"); }
QString ToolVariants::chosenKey() { return QStringLiteral("toolVariants/chosen"); }

QString ToolVariants::chosen(const QString& family) const { return m_chosen.value(family); }

QString ToolVariants::toolbarVariant(const QString& family) const {
  return m_sync ? m_chosen.value(family) : QString();
}

void ToolVariants::choose(const QString& family, const QString& id) {
  if (family.isEmpty() || id.isEmpty() || m_chosen.value(family) == id) {
    return;
  }
  m_chosen.insert(family, id);
  save();
  qDebug().noquote() << QStringLiteral("Tool variant %1: %2").arg(family, id);
  emit chosenChanged(family);
}

bool ToolVariants::chooseFromToolbar(const QString& family, const QString& id) {
  if (!m_sync) {
    return false;
  }
  choose(family, id);
  return true;
}

void ToolVariants::setRemember(bool on) {
  if (on == m_remember) {
    return;
  }
  m_remember = on;
  QSettings settings;
  settings.setValue(rememberKey(), on);
  if (on) {
    save();
  } else {
    settings.remove(chosenKey()); // the next session starts from the defaults
  }
  qDebug().noquote() << QStringLiteral("Tool variants remembered: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  emit optionsChanged();
}

void ToolVariants::setSync(bool on) {
  if (on == m_sync) {
    return;
  }
  m_sync = on;
  QSettings().setValue(syncKey(), on);
  qDebug().noquote() << QStringLiteral("Tool variants shared with the toolbar: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  emit optionsChanged();
  emit toolbarChanged();
}

QString ToolVariants::describe() const {
  QStringList parts;
  for (auto it = m_chosen.cbegin(); it != m_chosen.cend(); ++it) {
    parts << QStringLiteral("%1=%2").arg(it.key().section(QLatin1Char('/'), -1), it.value());
  }
  std::sort(parts.begin(), parts.end());
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
}

void ToolVariants::save() const {
  if (!m_remember) {
    return;
  }
  QVariantMap kept;
  for (auto it = m_chosen.cbegin(); it != m_chosen.cend(); ++it) {
    kept.insert(it.key(), it.value());
  }
  QSettings().setValue(chosenKey(), kept);
}

} // namespace mitcad
