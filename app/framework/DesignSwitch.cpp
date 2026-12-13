// SPDX-License-Identifier: MIT
#include "DesignSwitch.hpp"

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QSettings>

namespace mitcad {

QString designSwitchOrderKey() { return QStringLiteral("documents/designSwitchOrder"); }
QString designSwitchOrderRecent() { return QStringLiteral("recent"); }
QString designSwitchOrderTabs() { return QStringLiteral("tabs"); }

QString designSwitchOrder() {
  const QString order = QSettings().value(designSwitchOrderKey(), designSwitchOrderRecent()).toString();
  return order == designSwitchOrderTabs() ? designSwitchOrderTabs() : designSwitchOrderRecent();
}

bool designSwitchInRecentOrder() { return designSwitchOrder() == designSwitchOrderRecent(); }

void saveDesignSwitchOrder(const QString& order) {
  QSettings().setValue(designSwitchOrderKey(),
                       order == designSwitchOrderTabs() ? designSwitchOrderTabs() : designSwitchOrderRecent());
}

QString settleDesignSwitchOrder(QSettings& settings) {
  if (settings.contains(designSwitchOrderKey())) {
    return QStringLiteral("kept %1").arg(settings.value(designSwitchOrderKey()).toString());
  }
  // Only this profile's own settings tell whether it is new: not the
  // system's or the organization's (fallbacks).
  const bool fallbacks = settings.fallbacksEnabled();
  settings.setFallbacksEnabled(false);
  const bool fresh = settings.allKeys().isEmpty();
  settings.setFallbacksEnabled(fallbacks);
  const QString order = fresh ? designSwitchOrderRecent() : designSwitchOrderTabs();
  settings.setValue(designSwitchOrderKey(), order);
  return QStringLiteral("%1: %2").arg(fresh ? QStringLiteral("new profile") : QStringLiteral("earlier profile"), order);
}

int wrappedIndex(int index, int step, int count) {
  if (count <= 0) return -1;
  const int moved = (index + step) % count;
  return moved < 0 ? moved + count : moved;
}

int switchStartIndex(int count, bool backward) {
  if (count < 2) return -1;
  return backward ? count - 1 : 1;
}

QList<int> openDesignsMatches(const QStringList& names, const QString& search) {
  const QString wanted = search.trimmed();
  QList<int> matches;
  for (int index = 0; index < names.size(); ++index) {
    if (wanted.isEmpty() || names.at(index).contains(wanted, Qt::CaseInsensitive)) matches.append(index);
  }
  return matches;
}

QStringList sameNameFolders(const QStringList& names, const QStringList& paths) {
  QHash<QString, int> counts;
  for (const QString& name : names) ++counts[name.toCaseFolded()];
  QStringList folders;
  for (int index = 0; index < names.size(); ++index) {
    const QString path = paths.value(index);
    if (counts.value(names.at(index).toCaseFolded()) > 1 && !path.isEmpty()) {
      folders.append(QDir::toNativeSeparators(QFileInfo(path).absolutePath()));
    } else {
      folders.append(QString());
    }
  }
  return folders;
}

QKeyCombination designSwitchKey(int key, Qt::KeyboardModifiers modifiers) {
  modifiers &= ~Qt::KeypadModifier;
  if (key == Qt::Key_Backtab) {
    key = Qt::Key_Tab;
    modifiers |= Qt::ShiftModifier;
  }
  return QKeyCombination(modifiers, static_cast<Qt::Key>(key));
}

bool designSwitchKeyMatches(const QKeySequence& binding, int key, Qt::KeyboardModifiers modifiers) {
  if (binding.count() != 1) return false;
  const QKeyCombination bound = binding[0];
  return designSwitchKey(bound.key(), bound.keyboardModifiers()) == designSwitchKey(key, modifiers);
}

Qt::Key designSwitchHoldKey(Qt::KeyboardModifiers modifiers) {
  if (modifiers & Qt::ControlModifier) return Qt::Key_Control;
  if (modifiers & Qt::AltModifier) return Qt::Key_Alt;
  return Qt::Key_unknown;
}

} // namespace mitcad
